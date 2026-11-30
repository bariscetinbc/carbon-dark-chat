//! Real WhatsApp companion connection.
//!
//! The UI never invents messages: everything here comes from the linked
//! phone through the WhatsApp Web protocol, or is sent back to it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use whatsapp_rust::prelude::*;
use whatsapp_rust::types::presence::ReceiptType;
use whatsapp_rust::wacore::store::DevicePropsOverride;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::ChatActivity;
use whatsapp_rust::{EditOptions, RevokeType};

#[derive(Clone, Debug)]
pub struct WaMessage {
    pub id: String,
    pub outgoing: bool,
    pub text: String,
    pub time: String,
    pub timestamp: i64,
}

#[derive(Clone, Debug)]
pub struct WaChat {
    pub jid: String,
    pub name: String,
    pub messages: Vec<WaMessage>,
    pub unread: u32,
}

#[derive(Clone, Debug)]
pub enum UiEvent {
    Qr(String),
    Status(String),
    /// A fresh scan completed and the phone accepted this companion.
    Paired,
    /// A previously linked device reconnected on its own. The phone has
    /// confirmed the link again, so this may unlock saved conversations.
    Reconnected,
    Unlinked,
    QrExpired,
    Chats(Vec<WaChat>),
    Message {
        chat: String,
        name: String,
        group: bool,
        message: WaMessage,
    },
    /// The phone confirmed a sent message; swap the local placeholder id for
    /// the real one so delivery receipts can find it.
    Sent {
        chat: String,
        local_id: String,
        real_id: String,
    },
    SendFailed {
        local_id: String,
        error: String,
    },
    /// The phone accepted an edit of a message we sent; the UI applies the
    /// new text only after this confirmation.
    MessageEdited {
        chat: String,
        id: String,
        text: String,
    },
    /// The phone accepted a revoke of a message we sent.
    MessageRevoked {
        chat: String,
        id: String,
    },
    /// An edit or revoke request failed, so the local row and any
    /// attempted wording must be restored for a retry.
    ChangeFailed {
        chat: String,
        id: String,
        action: String,
        error: String,
        attempted_text: Option<String>,
    },
    Receipt {
        chat: String,
        ids: Vec<String>,
        /// The recipient read the message: two blue ticks.
        read: bool,
        /// The recipient's device received it: two grey ticks.
        delivered: bool,
        /// The server refused it: red failure mark.
        failed: bool,
        /// Group receipts describe one participant, not every recipient.
        group: bool,
    },
    Typing {
        chat: String,
        active: bool,
    },
    /// A contact name resolved from sync/address book.
    ContactName {
        jid: String,
        name: String,
    },
}

#[derive(Clone, Copy)]
enum SessionCommand {
    /// Drop the saved phone link and start the QR flow again.
    ClearStore,
    /// Stop this session. `clear_store` also erases its saved phone link when
    /// the account itself is being removed, not merely unlinked in place.
    Shutdown { clear_store: bool },
}

pub struct WhatsApp {
    ui: UnboundedSender<UiEvent>,
    events: Mutex<UnboundedReceiver<UiEvent>>,
    /// `None` for a session that could not start; the UI still needs a safe
    /// placeholder to receive status messages from.
    runtime: Option<Arc<tokio::runtime::Runtime>>,
    client: Option<Arc<Mutex<Option<Arc<Client>>>>>,
    control: UnboundedSender<SessionCommand>,
}

impl WhatsApp {
    /// Start the companion session in the background. An existing device link
    /// reconnects automatically; a fresh install produces a QR code event.
    pub fn start(store_path: PathBuf) -> Result<Self, String> {
        let (ui_tx, ui_rx) = mpsc::unbounded_channel::<UiEvent>();
        let (control_tx, control_rx) = mpsc::unbounded_channel::<SessionCommand>();
        let client: Arc<Mutex<Option<Arc<Client>>>> = Arc::new(Mutex::new(None));
        let runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .map_err(|e| e.to_string())?,
        );
        let session_runtime = Arc::clone(&runtime);
        let session_ui = ui_tx.clone();
        let session_control = control_tx.clone();
        let session_client = Arc::clone(&client);
        let thread_name = format!(
            "wa-{}",
            store_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("session")
        );

        std::thread::Builder::new()
            .name(thread_name)
            .spawn(move || {
                session_runtime.block_on(run_sessions(
                    store_path,
                    session_ui,
                    session_control,
                    control_rx,
                    session_client,
                ));
            })
            .map_err(|e| e.to_string())?;

        Ok(Self {
            ui: ui_tx,
            events: Mutex::new(ui_rx),
            runtime: Some(runtime),
            client: Some(client),
            control: control_tx,
        })
    }

    /// A usable placeholder when no runtime can be created. It shows status
    /// text and can be dropped safely, but it cannot send messages.
    pub fn unavailable() -> Self {
        let (ui_tx, ui_rx) = mpsc::unbounded_channel::<UiEvent>();
        let (control_tx, _control_rx) = mpsc::unbounded_channel::<SessionCommand>();
        Self {
            ui: ui_tx,
            events: Mutex::new(ui_rx),
            runtime: None,
            client: None,
            control: control_tx,
        }
    }

    pub fn try_recv(&self) -> Option<UiEvent> {
        self.events.lock().unwrap().try_recv().ok()
    }

    /// Drop the saved companion link and mint a fresh QR code.
    pub fn relink(&self) {
        let _ = self.control.send(SessionCommand::ClearStore);
    }

    /// Stop this session and erase its local link, used when the account is
    /// removed for good rather than just unlinked in Settings.
    pub fn forget(&self) {
        let _ = self
            .control
            .send(SessionCommand::Shutdown { clear_store: true });
    }

    /// Send a plain text message to a real WhatsApp chat. `local_id` comes
    /// from the UI so the echoed message and the phone's receipt refer to the
    /// same row even when identical texts arrive within one minute.
    fn connection(&self) -> Result<(Arc<tokio::runtime::Runtime>, Arc<Client>), String> {
        let runtime = Arc::clone(
            self.runtime
                .as_ref()
                .ok_or_else(|| "WhatsApp is not available".to_owned())?,
        );
        let client = self
            .client
            .as_ref()
            .ok_or_else(|| "WhatsApp is not available".to_owned())?
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| "WhatsApp is not connected yet".to_owned())?;
        Ok((runtime, client))
    }

    pub fn send(&self, jid: &str, text: &str, local_id: &str) -> Result<(), String> {
        let (runtime, client) = self.connection()?;
        let to: Jid = jid
            .parse()
            .map_err(|_| format!("{jid} is not a WhatsApp address"))?;
        let message = wa::Message::text(text);
        let reporter = self.ui.clone();
        let chat = jid.to_owned();
        let local = local_id.to_owned();
        runtime.spawn(async move {
            match client.send(SendRequest::new(&to, message)).await {
                Ok(result) => {
                    let _ = reporter.send(UiEvent::Sent {
                        chat,
                        local_id: local,
                        real_id: result.message_id.to_string(),
                    });
                }
                Err(err) => {
                    let _ = reporter.send(UiEvent::SendFailed {
                        local_id: local,
                        error: err.to_string(),
                    });
                }
            }
        });
        Ok(())
    }

    /// Change the text of a message already sent, for everyone in the chat.
    /// The id must be the phone's real message id, not a local placeholder.
    pub fn edit(&self, jid: &str, id: &str, text: &str) -> Result<(), String> {
        let (runtime, client) = self.connection()?;
        if id.is_empty() || id.starts_with("local-") {
            return Err("Wait for the phone to confirm this message first".to_owned());
        }
        let to: Jid = jid
            .parse()
            .map_err(|_| format!("{jid} is not a WhatsApp address"))?;
        let reporter = self.ui.clone();
        let chat = jid.to_owned();
        let message_id = id.to_owned();
        let new_text = text.to_owned();
        runtime.spawn(async move {
            match client
                .edit_message_raw(
                    to,
                    message_id.clone(),
                    wa::Message::text(&new_text),
                    EditOptions::default(),
                )
                .await
            {
                Ok(_) => {
                    let _ = reporter.send(UiEvent::MessageEdited {
                        chat,
                        id: message_id,
                        text: new_text,
                    });
                }
                Err(err) => {
                    let _ = reporter.send(UiEvent::ChangeFailed {
                        chat,
                        id: message_id,
                        action: "edit".to_owned(),
                        error: err.to_string(),
                        attempted_text: Some(new_text),
                    });
                }
            }
        });
        Ok(())
    }

    /// Revoke a message we sent, so the phone shows "This message was deleted"
    /// for everyone instead of merely hiding the row in this window.
    pub fn revoke(&self, jid: &str, id: &str) -> Result<(), String> {
        let (runtime, client) = self.connection()?;
        if id.is_empty() || id.starts_with("local-") {
            return Err("Wait for the phone to confirm this message first".to_owned());
        }
        let to: Jid = jid
            .parse()
            .map_err(|_| format!("{jid} is not a WhatsApp address"))?;
        let reporter = self.ui.clone();
        let chat = jid.to_owned();
        let message_id = id.to_owned();
        runtime.spawn(async move {
            match client
                .revoke_message_raw(to, message_id.clone(), RevokeType::Sender)
                .await
            {
                Ok(_) => {
                    let _ = reporter.send(UiEvent::MessageRevoked {
                        chat,
                        id: message_id,
                    });
                }
                Err(err) => {
                    let _ = reporter.send(UiEvent::ChangeFailed {
                        chat,
                        id: message_id,
                        action: "delete".to_owned(),
                        error: err.to_string(),
                        attempted_text: None,
                    });
                }
            }
        });
        Ok(())
    }
}

impl Drop for WhatsApp {
    fn drop(&mut self) {
        // Removing an account or closing the app must not leave its companion
        // session reconnecting in the background with no UI to receive events.
        let _ = self
            .control
            .send(SessionCommand::Shutdown { clear_store: false });
    }
}

/// Keep one session alive across QR rotations and link resets. When the SDK
/// ends a session (expired QR, logout, dropped socket) we either reconnect or
/// erase the stale link and open the fresh QR flow without restarting the app.
async fn run_sessions(
    path: PathBuf,
    ui: UnboundedSender<UiEvent>,
    control_tx: UnboundedSender<SessionCommand>,
    mut control_rx: UnboundedReceiver<SessionCommand>,
    client_slot: Arc<Mutex<Option<Arc<Client>>>>,
) {
    let mut shutdown = false;

    loop {
        if shutdown {
            return;
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let store = match SqliteStore::open(&path.to_string_lossy()).await {
            Ok(store) => store,
            Err(err) => {
                let _ = ui.send(UiEvent::Status(format!(
                    "Could not open the WhatsApp store: {err}"
                )));
                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            }
        };

        let reporter = ui.clone();
        let session_control = control_tx.clone();
        let bot = match Bot::builder()
            .with_backend(store)
            // WhatsApp shows the companion's `os` string in Linked Devices on
            // the phone. The SDK defaults it to "rust"; use our own name so
            // the phone says Carbon instead.
            .with_device_props(carbon_device_props())
            .on_event(move |event, _client| {
                let reporter = reporter.clone();
                let control = session_control.clone();
                async move {
                    translate(&event, &reporter, &control);
                }
            })
            .build()
            .await
        {
            Ok(bot) => bot,
            Err(err) => {
                let _ = ui.send(UiEvent::Status(format!("Could not start WhatsApp: {err}")));
                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            }
        };

        let mut handle = bot.spawn();
        let client = handle.client();
        *client_slot.lock().unwrap() = Some(Arc::clone(&client));
        let _ = ui.send(UiEvent::Status("Waiting to connect".to_owned()));

        let mut clear_store = false;
        tokio::select! {
            _ = &mut handle => {}
            command = control_rx.recv() => {
                match command {
                    Some(SessionCommand::ClearStore) => clear_store = true,
                    Some(SessionCommand::Shutdown { clear_store: forget }) => {
                        clear_store |= forget;
                        shutdown = true;
                    }
                    None => shutdown = true,
                }
                let _ = client.shutdown().await;
                let _ = (&mut handle).await;
            }
        }
        while let Ok(command) = control_rx.try_recv() {
            match command {
                SessionCommand::ClearStore => clear_store = true,
                SessionCommand::Shutdown {
                    clear_store: forget,
                } => {
                    clear_store |= forget;
                    shutdown = true;
                }
            }
        }

        drop(client);
        *client_slot.lock().unwrap() = None;
        drop(handle);

        if clear_store {
            remove_store_files(&path);
        }
        if shutdown {
            return;
        }
        if clear_store {
            let _ = ui.send(UiEvent::Status("Preparing a fresh link code…".to_owned()));
            tokio::time::sleep(Duration::from_millis(400)).await;
        } else {
            tokio::time::sleep(Duration::from_millis(900)).await;
        }
    }
}

fn remove_store_files(path: &Path) {
    let base = path.to_string_lossy();
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{base}{suffix}"));
    }
}

/// The name WhatsApp shows for this companion in the phone's Linked Devices
/// list. The SDK's default is "rust", which is what the phone reported.
fn carbon_device_props() -> DevicePropsOverride {
    // Keep the SDK's platform type and sync settings: only the visible name
    // changes, so we do not impersonate a specific browser or ask for a
    // different history backfill.
    DevicePropsOverride::new().with_os("Carbon")
}

fn translate(
    event: &Event,
    ui: &UnboundedSender<UiEvent>,
    control: &UnboundedSender<SessionCommand>,
) {
    match event {
        Event::PairingQrCode(qr) => {
            let _ = ui.send(UiEvent::Qr(qr.code.clone()));
            let _ = ui.send(UiEvent::Status(format!(
                "Scan the code to link your phone · valid {}s",
                qr.timeout.as_secs()
            )));
        }
        Event::PairSuccess(_) => {
            let _ = ui.send(UiEvent::Paired);
            let _ = ui.send(UiEvent::Status("Linked. Loading your chats…".to_owned()));
        }
        // A saved link still needs the phone to confirm it. Connected means
        // the phone accepted this companion again, so the UI may unlock the
        // conversations it already saved; a QR is only needed for a new link.
        Event::Connected(_) => {
            let _ = ui.send(UiEvent::Reconnected);
            let _ = ui.send(UiEvent::Status("Connected to your phone".to_owned()));
        }
        Event::PairingQrCodesExhausted(_) => {
            let _ = ui.send(UiEvent::QrExpired);
            let _ = ui.send(UiEvent::Status(
                "That code expired. Getting a fresh one…".to_owned(),
            ));
        }
        Event::Disconnected(_) => {
            let _ = ui.send(UiEvent::Status("Disconnected — trying again".to_owned()));
        }
        Event::LoggedOut(_) => {
            let _ = ui.send(UiEvent::Unlinked);
            let _ = ui.send(UiEvent::Status(
                "This device was unlinked. Getting a fresh code…".to_owned(),
            ));
            let _ = control.send(SessionCommand::ClearStore);
        }
        Event::Messages(batch) => {
            for item in batch.iter() {
                let Some(text) = item.message.text_content() else {
                    continue;
                };
                let chat = item.info.source.chat.to_string();
                let sender_jid = item.info.source.sender.to_string();
                let sender = crate::data::friendly_contact_name(
                    if item.info.push_name.is_empty() {
                        None
                    } else {
                        Some(item.info.push_name.as_str())
                    },
                    &sender_jid,
                );
                if !item.info.source.is_from_me && !item.info.push_name.is_empty() {
                    send_contact_name(ui, &sender_jid, &item.info.push_name);
                }
                let chat_name = (!item.info.source.is_group && !item.info.source.is_from_me)
                    .then(|| sender.clone());
                let stamp = item.info.timestamp.as_secs();
                let message = WaMessage {
                    id: item.info.id.to_string(),
                    outgoing: item.info.source.is_from_me,
                    text: text.to_owned(),
                    time: clock(stamp),
                    timestamp: stamp,
                };
                let _ = ui.send(UiEvent::Message {
                    chat: chat.clone(),
                    name: chat_name.unwrap_or_else(|| friendly_name(&chat)),
                    group: item.info.source.is_group,
                    message,
                });
            }
        }
        Event::HistorySync(sync) => {
            let Some(history) = sync.get() else { return };
            // Names travel ahead of conversations in this event. Collect them
            // first so every chat below is built with the best name available,
            // and send them as ContactName events as well so the UI keeps them
            // for chats created later by live messages.
            let mut names: HashMap<String, String> = HashMap::new();
            for pn in &history.pushnames {
                let id = pn.id.as_deref().unwrap_or("").trim();
                let name = pn.pushname.as_deref().unwrap_or("").trim();
                if !id.is_empty() && !name.is_empty() {
                    names.insert(crate::data::normalize_jid(id), name.to_owned());
                }
            }
            // Inline contacts are the phone's address book: unlike push names,
            // these are the saved names a person expects to see in the list.
            for contact in &history.inline_contacts {
                let name = [
                    contact.full_name.as_deref(),
                    contact.first_name.as_deref(),
                    contact.username.as_deref(),
                ]
                .into_iter()
                .flatten()
                .map(str::trim)
                .find(|n| !n.is_empty());
                let Some(name) = name else { continue };
                for jid in [contact.pn_jid.as_deref(), contact.lid_jid.as_deref()]
                    .into_iter()
                    .flatten()
                    .map(str::trim)
                    .filter(|jid| !jid.is_empty())
                {
                    names.insert(crate::data::normalize_jid(jid), name.to_owned());
                }
            }
            for conv in &history.conversations {
                if let Some(name) = conv
                    .name
                    .as_deref()
                    .map(str::trim)
                    .filter(|n| !n.is_empty())
                {
                    names.insert(crate::data::normalize_jid(&conv.id), name.to_owned());
                }
            }
            for (jid, name) in &names {
                send_contact_name(ui, jid, name);
            }
            let mut chats = Vec::new();
            for conv in &history.conversations {
                if conv.id.is_empty() || chats.len() >= 120 {
                    continue;
                }
                let name = crate::data::friendly_contact_name(
                    names
                        .get(&crate::data::normalize_jid(&conv.id))
                        .map(String::as_str)
                        .or(conv.name.as_deref()),
                    &conv.id,
                );
                let messages = conv
                    .messages
                    .iter()
                    .rev()
                    .take(80)
                    .filter_map(|entry| {
                        let wrapped = entry.message.as_option()?;
                        let proto = wrapped.message.as_option()?;
                        let text = proto.text_content()?;
                        let outgoing = wrapped
                            .key
                            .as_option()
                            .and_then(|key| key.from_me)
                            .unwrap_or(false);
                        let stamp = (wrapped.message_timestamp.unwrap_or(0) / 1000) as i64;
                        let sender_jid = wrapped
                            .key
                            .as_option()
                            .and_then(|k| k.participant.clone().or_else(|| k.remote_jid.clone()))
                            .unwrap_or_else(|| conv.id.clone());
                        if !outgoing {
                            if let Some(push) = wrapped.push_name.as_deref() {
                                let trimmed = push.trim();
                                if !trimmed.is_empty() {
                                    send_contact_name(ui, &sender_jid, trimmed);
                                }
                            }
                        }
                        Some(WaMessage {
                            id: wrapped
                                .key
                                .as_option()
                                .and_then(|key| key.id.clone())
                                .unwrap_or_default(),
                            outgoing,
                            text: text.to_owned(),
                            time: clock(stamp),
                            timestamp: stamp,
                        })
                    })
                    .collect();
                chats.push(WaChat {
                    jid: conv.id.clone(),
                    name,
                    messages,
                    unread: conv.unread_count.unwrap_or(0),
                });
            }
            if !chats.is_empty() {
                let _ = ui.send(UiEvent::Chats(chats));
            }
        }
        Event::Receipt(receipt) => {
            // Delivery and read receipts use the real message ids, so the UI
            // can update a row in place instead of appending a duplicate.
            let read = matches!(
                receipt.r#type,
                ReceiptType::Read
                    | ReceiptType::ReadSelf
                    | ReceiptType::Played
                    | ReceiptType::PlayedSelf
            );
            // `Sent` means "sent but NOT delivered" in this library: it must
            // keep the single tick. Only a real delivery ack earns the second
            // grey tick; a read ack earns the blue pair.
            let delivered = matches!(receipt.r#type, ReceiptType::Delivered);
            let failed = matches!(receipt.r#type, ReceiptType::ServerError);
            if !read && !delivered && !failed {
                return;
            }
            let ids = receipt
                .message_ids
                .iter()
                .map(|id| id.to_string())
                .collect();
            let _ = ui.send(UiEvent::Receipt {
                chat: receipt.source.chat.to_string(),
                ids,
                read,
                delivered,
                failed,
                group: receipt.source.is_group,
            });
        }
        Event::ChatPresence(presence) => {
            let active = matches!(
                presence.state,
                ChatActivity::Typing | ChatActivity::RecordingAudio
            );
            let _ = ui.send(UiEvent::Typing {
                chat: presence.source.chat.to_string(),
                active,
            });
        }
        Event::ContactUpdate(update) => {
            let name = update
                .action
                .full_name
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .or(update
                    .action
                    .first_name
                    .as_deref()
                    .filter(|s| !s.trim().is_empty()));
            if let Some(name) = name {
                send_contact_name(ui, &update.jid.to_string(), name);
            }
        }
        // `ContactUpdated` carries no name payload here. Sending a generic
        // "Contact updated" status would overwrite the more useful connection
        // status, so it is intentionally left to the catch-all below.
        _ => {}
    }
}

fn send_contact_name(ui: &UnboundedSender<UiEvent>, jid: &str, name: &str) {
    let _ = ui.send(UiEvent::ContactName {
        jid: jid.to_owned(),
        name: name.to_owned(),
    });
}

fn friendly_name(jid: &str) -> String {
    let user = jid.split('@').next().unwrap_or(jid);
    user.split(':').next().unwrap_or(user).to_owned()
}

fn clock(secs: i64) -> String {
    let seconds = secs.rem_euclid(86_400);
    let hour = seconds / 3600;
    let minute = (seconds % 3600) / 60;
    let suffix = if hour >= 12 { "PM" } else { "AM" };
    let h12 = match hour % 12 {
        0 => 12,
        h => h,
    };
    format!("{h12}:{minute:02} {suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linked_device_name_is_carbon() {
        let props = carbon_device_props();
        assert_eq!(props.os.as_deref(), Some("Carbon"));
        assert!(props.platform_type.is_none());
    }
}
