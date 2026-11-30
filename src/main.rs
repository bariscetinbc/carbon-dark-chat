mod data;
mod prefs;
mod state;
mod theme;
mod wa;

use data::{
    chat_transcript, external_account, friendly_contact_name, initials_for, mark_delivery,
    merge_message, message_matches, safe_file_part, same_message_id, Account, AccountKind, Chat,
    Delivery, Filter, Message, MessageKind,
};
use eframe::egui::{
    self, Align, Align2, Color32, Context, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect,
    RichText, ScrollArea, Sense, Shape, Stroke, TextEdit, TextStyle, TextureHandle, Ui, UiBuilder,
    Vec2, Window,
};
use std::collections::BTreeMap;
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
use std::process::Command;
use theme::{apply_visuals, Palette, ThemeChoice};
use wa::{UiEvent, WaChat, WaMessage, WhatsApp};

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsPage {
    Appearance,
    Accounts,
    Chats,
    Privacy,
    Notifications,
    Advanced,
}

impl SettingsPage {
    fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Accounts => "Accounts",
            Self::Chats => "Chats",
            Self::Privacy => "Privacy",
            Self::Notifications => "Notifications",
            Self::Advanced => "Advanced",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Appearance => "Colours, spacing and text size",
            Self::Accounts => "People and services in this window",
            Self::Chats => "How conversations look and behave",
            Self::Privacy => "Locking and linking",
            Self::Notifications => "What tells you a message arrived",
            Self::Advanced => "Data, shortcuts and details",
        }
    }
}

#[derive(Clone)]
struct Shot {
    path: String,
    frames: usize,
    target: usize,
    requested: bool,
}

struct WaAccount {
    wa: WhatsApp,
    status: String,
    paired: bool,
    /// True when this session opened from a saved link. A reconnect on such a
    /// session is the phone confirming the same device again.
    saved_link: bool,
    qr: Option<String>,
    qr_texture: Option<(String, TextureHandle)>,
}

struct ChatApp {
    accounts: Vec<Account>,
    wa_accounts: Vec<Option<WaAccount>>, // aligned with accounts
    account: usize,
    /// True once an account screen is open. Startup opens WhatsApp directly.
    session_active: bool,
    chat: String,
    filter: Filter,
    search: String,
    draft: String,
    theme: ThemeChoice,
    applied_theme: Option<(ThemeChoice, f32, bool)>,
    font_scale: f32,
    cozy: bool,
    settings_open: bool,
    settings_page: SettingsPage,
    account_menu: bool,
    new_chat_open: bool,
    attach_open: bool,
    chat_menu_open: bool,
    /// Set when a WhatsApp account is deliberately added, so its link screen can be cancelled.
    adding_whatsapp: Option<usize>,
    menu_opened_this_frame: bool,
    focused_message: Option<usize>,
    /// A sent message whose text is being changed. The composer becomes the
    /// edit box; saving sends a WhatsApp edit instead of a new message.
    editing_message: Option<usize>,
    playing_voice: Option<usize>,
    hide_previews: bool,
    notifications: bool,
    sound: bool,
    enter_sends: bool,
    app_lock: bool,
    locked: bool,
    passcode: String,
    toast: Option<(String, f64)>,
    shot: Option<Shot>,
    display_name: String,
    start_chat_input: String,
    new_account_name: String,
    new_service_kind: AccountKind,
    new_service_url: String,
    /// Account being renamed in Settings, and the edit buffer for its name.
    rename_account: Option<usize>,
    rename_input: String,
    /// Delivery/read receipts that arrived before the phone confirmed a send,
    /// kept until the temporary id is replaced by the real message id.
    pending_receipts: BTreeMap<String, Delivery>,
    /// JID and expiry of the last "typing" presence, shown in the chat header.
    typing: Option<(String, f64)>,
    /// Faint wallpaper doodles behind the bubbles, as in ZapFast.
    wallpaper: bool,
    /// Searchable emoji panel that stays open while choosing.
    emoji_open: bool,
    emoji_query: String,
    /// Search within the open conversation, separate from the chat-list search.
    message_search_open: bool,
    message_search: String,
}

/// Glyph, plain name and common search words. The short name is drawn beside
/// the glyph so the picker is still usable without a colour emoji font.
const EMOJI: &[(&str, &str, &str)] = &[
    ("😀", "smile", "happy grin"),
    ("😂", "laugh", "joy tears funny"),
    ("🥰", "love", "heart affection"),
    ("😊", "blush", "shy happy"),
    ("😍", "heart eyes", "love wow"),
    ("🤔", "thinking", "hmm consider"),
    ("🙂", "slight smile", "okay"),
    ("😎", "cool", "sunglasses"),
    ("😭", "cry", "sad tears"),
    ("😡", "angry", "mad"),
    ("😴", "sleep", "tired zzz"),
    ("🤯", "mind blown", "shock wow"),
    ("👍", "thumbs up", "yes ok good"),
    ("👎", "thumbs down", "no bad"),
    ("👏", "clap", "applause bravo"),
    ("🙌", "raise hands", "celebrate"),
    ("🤝", "handshake", "deal thanks"),
    ("🙏", "thanks", "please pray"),
    ("💪", "strong", "muscle power"),
    ("✌️", "peace", "victory"),
    ("❤️", "red heart", "love"),
    ("🧡", "orange heart", "love"),
    ("💚", "green heart", "love"),
    ("💙", "blue heart", "love"),
    ("💜", "purple heart", "love"),
    ("🔥", "fire", "hot lit"),
    ("✨", "sparkles", "shine magic"),
    ("🎉", "party", "celebrate birthday"),
    ("🎂", "cake", "birthday"),
    ("🌟", "star", "favourite shine"),
    ("🌿", "leaf", "nature plant"),
    ("🌈", "rainbow", "colour pride"),
    ("☕", "coffee", "tea drink"),
    ("🍕", "pizza", "food"),
    ("🍔", "burger", "food"),
    ("🐶", "dog", "puppy pet"),
    ("🐱", "cat", "kitten pet"),
    ("🚀", "rocket", "launch fast"),
    ("💯", "hundred", "perfect score"),
    ("✅", "check", "done yes"),
    ("❌", "cross", "no wrong"),
    ("⚠️", "warning", "careful"),
    ("💡", "idea", "light bulb"),
    ("📌", "pin", "important"),
    ("📎", "paperclip", "attach file"),
    ("📷", "camera", "photo picture"),
    ("🎵", "music", "song audio"),
    ("⏰", "alarm", "time reminder"),
    ("🤖", "robot", "bot computer"),
];

impl ChatApp {
    fn new(ctx: &Context, shot: Option<Shot>) -> Self {
        let prefs = prefs::Prefs::load();
        let (mut accounts, display_name) = match state::load() {
            Some(saved) => (saved.accounts, saved.display_name),
            None => (
                vec![data::empty_whatsapp_account(0)],
                std::env::var("USER").unwrap_or_else(|_| "You".to_owned()),
            ),
        };
        for account in &mut accounts {
            // Returning confirmed accounts reopen their saved conversations;
            // a fresh link stays hidden until the phone confirms the device.
            if account.initials.trim().is_empty() {
                account.initials = initials_for(&account.name);
            }
        }
        let mut wa_accounts = Vec::new();
        for (i, a) in accounts.iter().enumerate() {
            wa_accounts.push(Self::start_wa_for(a, i));
        }
        // A login without its companion store cannot reconnect; it needs a
        // fresh code instead of a permanently empty chat screen.
        for (i, account) in accounts.iter_mut().enumerate() {
            let saved_link = wa_accounts
                .get(i)
                .and_then(|w| w.as_ref())
                .is_some_and(|w| w.saved_link);
            if account.kind.is_whatsapp() && account.logged_in && !saved_link {
                account.logged_in = false;
            }
        }
        let startup_account = Self::startup_account(&accounts, |i| {
            wa_accounts
                .get(i)
                .and_then(|w| w.as_ref())
                .is_some_and(|w| w.paired)
        });
        let startup_chat = first_chat_name(&accounts, startup_account).unwrap_or_default();
        let has_accounts = !accounts.is_empty();
        let mut app = Self {
            accounts,
            wa_accounts,
            account: startup_account,
            session_active: has_accounts,
            chat: startup_chat,
            filter: Filter::All,
            search: String::new(),
            draft: String::new(),
            theme: prefs.theme,
            applied_theme: None,
            font_scale: prefs.font_scale,
            cozy: prefs.cozy,
            settings_open: false,
            settings_page: SettingsPage::Appearance,
            account_menu: false,
            new_chat_open: false,
            attach_open: false,
            chat_menu_open: false,
            adding_whatsapp: None,
            menu_opened_this_frame: false,
            focused_message: None,
            editing_message: None,
            playing_voice: None,
            hide_previews: prefs.hide_previews,
            notifications: prefs.notifications,
            sound: prefs.sound,
            enter_sends: prefs.enter_sends,
            app_lock: prefs.app_lock,
            locked: false,
            passcode: String::new(),
            toast: None,
            shot,
            display_name,
            start_chat_input: String::new(),
            new_account_name: String::new(),
            new_service_kind: AccountKind::Telegram,
            new_service_url: AccountKind::Telegram.default_url().to_owned(),
            rename_account: None,
            rename_input: String::new(),
            pending_receipts: BTreeMap::new(),
            typing: None,
            wallpaper: prefs.wallpaper,
            emoji_open: false,
            emoji_query: String::new(),
            message_search_open: false,
            message_search: String::new(),
        };
        app.setup_style(ctx);
        app.persist();
        app
    }

    /// Startup opens WhatsApp directly: a confirmed returning account first,
    /// then the saved quick pick, then the first WhatsApp account (which shows
    /// its QR screen until it is linked).
    fn startup_account(accounts: &[Account], paired: impl Fn(usize) -> bool) -> usize {
        accounts
            .iter()
            .enumerate()
            .find(|(i, a)| a.kind.is_whatsapp() && paired(*i))
            .map(|(i, _)| i)
            .or_else(|| {
                accounts
                    .iter()
                    .position(|a| a.is_default && a.kind.is_whatsapp())
            })
            .or_else(|| accounts.iter().position(|a| a.kind.is_whatsapp()))
            .unwrap_or(0)
    }

    /// A returning account needs both a remembered phone confirmation and its
    /// companion store. Without the store there is nothing to reconnect to.
    fn opens_saved_chats(account: &Account, saved_link: bool) -> bool {
        account.kind.is_whatsapp() && account.logged_in && saved_link
    }

    fn start_wa_for(account: &Account, idx: usize) -> Option<WaAccount> {
        if account.kind != AccountKind::WhatsApp {
            return None;
        }
        let id = if account.service_id.trim().is_empty() {
            format!("whatsapp-{idx}")
        } else {
            account.service_id.clone()
        };
        let _ = std::fs::create_dir_all(state::data_dir());
        let path = state::data_dir().join(format!("{id}.db"));
        // A confirmed link is remembered on the account, so returning users
        // open straight into their saved chats. Only a new or unlinked account
        // is shown the QR screen.
        let saved_link = std::fs::metadata(&path).is_ok_and(|m| m.len() > 0);
        let returning = Self::opens_saved_chats(account, saved_link);
        let initial_status = if returning {
            "Reconnecting to your phone…".to_owned()
        } else {
            "Opening WhatsApp…".to_owned()
        };
        let fallback = state::data_dir().join(format!("wa-fallback-{idx}.db"));
        let fallback_saved = std::fs::metadata(&fallback).is_ok_and(|m| m.len() > 0);
        match WhatsApp::start(path) {
            Ok(wa) => Some(WaAccount {
                wa,
                status: initial_status,
                paired: returning,
                saved_link,
                qr: None,
                qr_texture: None,
            }),
            Err(err) => match WhatsApp::start(fallback) {
                Ok(wa) => Some(WaAccount {
                    wa,
                    status: format!("Primary store unavailable: {err}"),
                    paired: Self::opens_saved_chats(account, fallback_saved),
                    saved_link: fallback_saved,
                    qr: None,
                    qr_texture: None,
                }),
                Err(fallback_err) => Some(WaAccount {
                    wa: WhatsApp::unavailable(),
                    status: format!("Could not start WhatsApp: {err}; fallback: {fallback_err}"),
                    paired: false,
                    saved_link: false,
                    qr: None,
                    qr_texture: None,
                }),
            },
        }
    }

    fn current_prefs(&self) -> prefs::Prefs {
        prefs::Prefs {
            theme: self.theme,
            font_scale: self.font_scale,
            cozy: self.cozy,
            wallpaper: self.wallpaper,
            enter_sends: self.enter_sends,
            hide_previews: self.hide_previews,
            notifications: self.notifications,
            sound: self.sound,
            app_lock: self.app_lock,
        }
    }

    fn persist(&self) {
        state::save(&self.accounts, &self.display_name);
        self.current_prefs().save();
    }

    /// Every saved conversation joined as plain text, shared by both export paths.
    fn all_chat_transcripts(&self) -> String {
        let mut all = String::new();
        for account in &self.accounts {
            for chat in &account.chats {
                all.push_str(&chat_transcript(
                    &format!("{} / {}", account.name, chat.name),
                    &chat.messages,
                ));
                all.push('\n');
            }
        }
        all
    }

    /// A receipt can arrive before the phone echoes the real message id. Hold
    /// the furthest state it reported until the temporary id is replaced.
    fn take_early_receipts(&mut self, id: &str) -> Delivery {
        let mut status = Delivery::Sent;
        for (pending, state) in &self.pending_receipts {
            if same_message_id(pending, id) {
                status = Delivery::advance(status, *state);
            }
        }
        self.pending_receipts
            .retain(|pending, _| !same_message_id(pending, id));
        status
    }

    /// Open the account list in Settings; `focus_name` jumps to the new-name field.
    fn open_account_settings(&mut self, ctx: &Context, focus_name: bool) {
        self.settings_page = SettingsPage::Accounts;
        self.settings_open = true;
        if focus_name {
            ctx.memory_mut(|m| m.request_focus(egui::Id::unique("new_account_name")));
        }
    }

    /// Save chat text to the app's own data folder. There is no extra file
    /// dialog dependency; the toast tells the person exactly where it went.
    fn save_chat(&mut self, ctx: &Context, all: bool) {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let dir = crate::state::data_dir().join("exports");
        if let Err(err) = std::fs::create_dir_all(&dir) {
            self.notify(format!("Could not create export folder: {err}"), ctx);
            return;
        }
        let (name, text) = if all {
            (
                format!("all-chats-{stamp}.txt"),
                self.all_chat_transcripts(),
            )
        } else {
            match self.chat() {
                Some(chat) => (
                    format!("{}-{stamp}.txt", safe_file_part(&chat.name)),
                    chat_transcript(&chat.name, &chat.messages),
                ),
                None => return,
            }
        };
        let path = dir.join(name);
        match std::fs::write(&path, text) {
            Ok(()) => self.notify(format!("Saved to {}", path.display()), ctx),
            Err(err) => self.notify(format!("Could not save chat: {err}"), ctx),
        }
    }

    /// A returning WhatsApp account starts with its saved chats open. A new
    /// account only opens them once the phone confirms the device by scan or
    /// by a confirmed reconnect.
    fn wa_paired(&self, ai: usize) -> bool {
        self.wa_accounts
            .get(ai)
            .and_then(|w| w.as_ref())
            .is_some_and(|w| w.paired)
    }

    /// Hide chat content for one account until the phone confirms this device
    /// again. Saved conversations remain on disk for an honest reconnect.
    fn clear_account_history(&mut self, ai: usize) {
        if let Some(account) = self.accounts.get_mut(ai) {
            account.chats.clear();
            account.contact_names.clear();
        }
        if self.account == ai {
            self.chat.clear();
        }
        self.focused_message = None;
        self.editing_message = None;
        self.draft.clear();
        self.playing_voice = None;
        self.typing = None;
    }

    fn open_wa_chat(&mut self, account: usize, jid: &str) {
        self.account = account;
        self.session_active = true;
        let name = self.accounts[account].contact_display_name(jid, None);
        let idx = if let Some(index) = self.accounts[account]
            .chats
            .iter()
            .position(|c| c.peer_id.as_deref() == Some(jid))
        {
            index
        } else {
            self.accounts[account]
                .chats
                .insert(0, Chat::whatsapp(&name, jid));
            0
        };
        self.chat = self.accounts[account].chats[idx].name.clone();
        self.accounts[account].chats[idx].unread = 0;
        self.focused_message = None;
        self.editing_message = None;
        self.draft.clear();
        self.persist();
    }

    fn merge_chats(&mut self, account_idx: usize, incoming: Vec<WaChat>) {
        let current_name = self.chat.clone();
        {
            let account = &mut self.accounts[account_idx];
            let mut merged = Vec::new();
            for item in incoming {
                let resolved = account.contact_display_name(&item.jid, Some(&item.name));
                let position = account
                    .chats
                    .iter()
                    .position(|c| c.peer_id.as_deref() == Some(item.jid.as_str()));
                let mut chat = match position {
                    Some(index) => account.chats.remove(index),
                    None => Chat::whatsapp(&resolved, &item.jid),
                };
                chat.name = resolved;
                chat.initials = initials_for(&chat.name);
                chat.status = if item.jid.contains("@g.us") {
                    "WhatsApp group".to_owned()
                } else {
                    "WhatsApp".to_owned()
                };
                chat.group = item.jid.contains("@g.us");
                chat.online = false;
                chat.unread = item.unread as usize;
                for message in item.messages {
                    let mut row = Message::text(&message.text, &message.time, message.outgoing);
                    row.id = message.id;
                    row.timestamp = message.timestamp;
                    row.delivery = if message.outgoing {
                        Delivery::Sent
                    } else {
                        Delivery::Delivered
                    };
                    merge_message(&mut chat.messages, row);
                }
                chat.messages.sort_by_key(|m| m.timestamp);
                if chat.messages.len() > 200 {
                    let extra = chat.messages.len() - 200;
                    chat.messages.drain(0..extra);
                }
                if let Some(last) = chat.messages.last() {
                    chat.preview = last.text.clone();
                    chat.time = last.time.clone();
                }
                merged.push(chat);
            }
            // Chats opened by hand before history sync stay visible too.
            for chat in account.chats.drain(..) {
                if chat.peer_id.is_some()
                    && !merged
                        .iter()
                        .any(|c| c.peer_id.as_deref() == chat.peer_id.as_deref())
                {
                    merged.push(chat);
                }
            }
            merged.sort_by_key(|c| std::cmp::Reverse(c.last_timestamp()));
            account.chats = merged;
        }
        if self.account == account_idx
            && !self.accounts[account_idx]
                .chats
                .iter()
                .any(|c| c.name == self.chat)
        {
            self.chat = first_chat_name(&self.accounts, account_idx).unwrap_or(current_name);
        }
    }

    fn add_wa_message(
        &mut self,
        account_idx: usize,
        chat_jid: &str,
        name: &str,
        group: bool,
        message: WaMessage,
        ctx: &Context,
    ) {
        let index = match self.accounts[account_idx]
            .chats
            .iter()
            .position(|c| c.peer_id.as_deref() == Some(chat_jid))
        {
            Some(index) => index,
            None => {
                self.accounts[account_idx]
                    .chats
                    .insert(0, Chat::whatsapp(name, chat_jid));
                0
            }
        };
        let selected = self.account == account_idx
            && self.chat == self.accounts[account_idx].chats[index].name;
        let text = message.text.clone();
        let time = message.time.clone();
        let now = ctx.input(|i| i.time);
        let resolved = self.accounts[account_idx].contact_display_name(chat_jid, Some(name));
        // A receipt can arrive before the phone echoes the send. Hold it until
        // the real message id is known so the ticks are not lost in between.
        let early_status = if message.outgoing {
            self.take_early_receipts(&message.id)
        } else {
            Delivery::Sent
        };
        let mut incoming = Message::text(&text, &time, message.outgoing);
        incoming.id = message.id.clone();
        incoming.timestamp = message.timestamp;
        incoming.delivery = if message.outgoing {
            early_status
        } else {
            Delivery::Delivered
        };
        incoming.born = now;
        let added = {
            let chat = &mut self.accounts[account_idx].chats[index];
            if !group && !resolved.trim().is_empty() && chat.name != resolved {
                chat.name = resolved.clone();
                chat.initials = initials_for(&resolved);
            }
            // The phone echoes our own sends back with its real id. Recognise
            // the optimistic row we already showed and adopt that id instead of
            // drawing the same message twice.
            let echoed = message.outgoing
                && chat.messages.iter_mut().any(|row| {
                    if row.outgoing
                        && row.id.starts_with("local-")
                        && row.text == text
                        && (row.timestamp == 0
                            || message.timestamp == 0
                            || (row.timestamp - message.timestamp).abs() <= 180)
                    {
                        row.id = incoming.id.clone();
                        row.time = incoming.time.clone();
                        row.timestamp = incoming.timestamp;
                        row.delivery = Delivery::advance(row.delivery, early_status);
                        row.born = now;
                        true
                    } else {
                        false
                    }
                });
            let added = if echoed {
                false
            } else {
                merge_message(&mut chat.messages, incoming)
            };
            chat.messages.sort_by_key(|m| m.timestamp);
            chat.group = group;
            if added {
                chat.preview = text.clone();
                chat.time = time.clone();
                if !selected && !message.outgoing {
                    chat.unread += 1;
                }
            }
            added
        };
        let display_name = self.accounts[account_idx]
            .chats
            .iter()
            .find(|c| c.peer_id.as_deref() == Some(chat_jid))
            .map(|c| c.name.clone())
            .unwrap_or_else(|| name.to_owned());
        if added && !selected && !message.outgoing && self.notifications {
            self.notify(format!("{display_name}: {text}"), ctx);
        }
    }

    fn handle_wa_events(&mut self, ctx: &Context) {
        let mut changed = false;
        for ai in 0..self.accounts.len() {
            if self.accounts[ai].kind != AccountKind::WhatsApp {
                continue;
            }
            let mut events = Vec::new();
            if let Some(wa) = self.wa_accounts.get_mut(ai).and_then(|w| w.as_mut()) {
                while let Some(event) = wa.wa.try_recv() {
                    events.push(event);
                }
            }
            for event in events {
                // Only link-state events pass while a new link is waiting for
                // phone confirmation. Saved chat content for a confirmed
                // returning account is already visible from the start.
                let state_event = matches!(
                    &event,
                    UiEvent::Qr(_)
                        | UiEvent::Status(_)
                        | UiEvent::Paired
                        | UiEvent::Reconnected
                        | UiEvent::Unlinked
                        | UiEvent::QrExpired
                );
                if !state_event && !self.wa_paired(ai) {
                    continue;
                }
                match event {
                    UiEvent::Qr(code) => {
                        let was_paired = self.wa_paired(ai);
                        if let Some(wa) = self.wa_accounts[ai].as_mut() {
                            wa.qr_texture = None;
                            wa.qr = Some(code);
                            wa.paired = false;
                        }
                        // A QR for a previously linked account means the phone
                        // no longer accepts that link, so saved chats must not
                        // linger as if the account were still logged in.
                        if was_paired {
                            self.accounts[ai].logged_in = false;
                            self.clear_account_history(ai);
                            changed = true;
                        }
                    }
                    UiEvent::Status(text) => {
                        if let Some(wa) = self.wa_accounts[ai].as_mut() {
                            wa.status = text;
                        }
                    }
                    UiEvent::Paired => {
                        // Only a first scan clears the model. A reconnect or a
                        // repeated scan confirmation must not erase the chats
                        // that just arrived from history sync.
                        let was_paired = self.wa_paired(ai);
                        if !was_paired {
                            self.clear_account_history(ai);
                        }
                        if let Some(wa) = self.wa_accounts[ai].as_mut() {
                            wa.paired = true;
                            clear_qr(wa);
                            wa.saved_link = true;
                        }
                        // Remember the confirmation so the next launch reopens
                        // these chats instead of locking them again.
                        self.accounts[ai].logged_in = true;
                        if self.adding_whatsapp == Some(ai) {
                            self.adding_whatsapp = None;
                        }
                        changed = true;
                    }
                    UiEvent::Reconnected => {
                        let (was_paired, can_unlock) =
                            match self.wa_accounts.get(ai).and_then(|w| w.as_ref()) {
                                Some(wa) => (wa.paired, wa.paired || wa.saved_link),
                                None => (false, false),
                            };
                        if let Some(wa) = self.wa_accounts[ai].as_mut() {
                            wa.status = if can_unlock {
                                "Connected — your chats are up to date".to_owned()
                            } else {
                                "Connected — scan to link a new phone".to_owned()
                            };
                            if can_unlock {
                                wa.paired = true;
                                clear_qr(wa);
                            }
                        }
                        if can_unlock && self.adding_whatsapp == Some(ai) {
                            self.adding_whatsapp = None;
                        }
                        if can_unlock && !was_paired {
                            self.accounts[ai].logged_in = true;
                        }
                        changed |= can_unlock && !was_paired;
                    }
                    UiEvent::Unlinked | UiEvent::QrExpired => {
                        self.clear_account_history(ai);
                        if let Some(wa) = self.wa_accounts[ai].as_mut() {
                            wa.paired = false;
                            wa.saved_link = false;
                            clear_qr(wa);
                        }
                        self.accounts[ai].logged_in = false;
                        changed = true;
                    }
                    UiEvent::Chats(chats) => {
                        self.merge_chats(ai, chats);
                        changed = true;
                    }
                    UiEvent::Message {
                        chat,
                        name,
                        group,
                        message,
                    } => {
                        let incoming = !message.outgoing;
                        self.add_wa_message(ai, &chat, &name, group, message, ctx);
                        if incoming && self.notifications && self.sound && !self.accounts[ai].muted
                        {
                            play_message_sound();
                        }
                        changed = true;
                    }
                    UiEvent::Sent {
                        chat,
                        local_id,
                        real_id,
                    } => {
                        // A read or delivery receipt may already be waiting for
                        // this id; apply the furthest state it reported.
                        let early_status = self.take_early_receipts(&real_id);
                        if let Some(c) = self.accounts[ai]
                            .chats
                            .iter_mut()
                            .find(|c| c.peer_id.as_deref() == Some(chat.as_str()))
                        {
                            if let Some(row) = c
                                .messages
                                .iter_mut()
                                .find(|m| same_message_id(&m.id, &local_id))
                            {
                                row.id = real_id;
                                row.delivery = Delivery::advance(row.delivery, early_status);
                            }
                        }
                        changed = true;
                    }
                    UiEvent::SendFailed { local_id, error } => {
                        for c in &mut self.accounts[ai].chats {
                            if let Some(row) = c.messages.iter_mut().find(|m| m.id == local_id) {
                                row.delivery = Delivery::advance(row.delivery, Delivery::Failed);
                            }
                        }
                        self.notify(format!("Not sent: {error}"), ctx);
                        changed = true;
                    }
                    UiEvent::MessageEdited { chat, id, text } => {
                        // Apply only after the phone accepts the edit. A later
                        // history echo of the original text cannot undo it.
                        for c in &mut self.accounts[ai].chats {
                            if c.peer_id.as_deref() != Some(chat.as_str()) {
                                continue;
                            }
                            if let Some(row) =
                                c.messages.iter_mut().find(|m| same_message_id(&m.id, &id))
                            {
                                // A late edit echo must not resurrect a revoked row.
                                if !row.deleted {
                                    row.text = text.clone();
                                    row.edited = true;
                                }
                            }
                            if c.messages
                                .last()
                                .is_some_and(|m| same_message_id(&m.id, &id) && !m.deleted)
                            {
                                c.preview = text.clone();
                            }
                        }
                        self.notify("Message edited for everyone".to_owned(), ctx);
                        changed = true;
                    }
                    UiEvent::MessageRevoked { chat, id } => {
                        for c in &mut self.accounts[ai].chats {
                            if c.peer_id.as_deref() != Some(chat.as_str()) {
                                continue;
                            }
                            if let Some(row) =
                                c.messages.iter_mut().find(|m| same_message_id(&m.id, &id))
                            {
                                row.text = "This message was deleted".to_owned();
                                row.deleted = true;
                                row.reaction = None;
                            }
                            if c.messages
                                .last()
                                .is_some_and(|m| same_message_id(&m.id, &id))
                            {
                                c.preview = "This message was deleted".to_owned();
                            }
                        }
                        self.notify("Message deleted for everyone".to_owned(), ctx);
                        changed = true;
                    }
                    UiEvent::ChangeFailed {
                        chat,
                        id,
                        action,
                        error,
                        attempted_text,
                    } => {
                        if action == "edit" {
                            // Restore the wording the person actually typed, not the
                            // old row text, so a failed edit can be retried.
                            let restore = self.accounts[ai]
                                .chats
                                .iter()
                                .find(|c| c.peer_id.as_deref() == Some(chat.as_str()))
                                .and_then(|c| {
                                    c.messages
                                        .iter()
                                        .position(|m| same_message_id(&m.id, &id))
                                        .map(|row| {
                                            (c.name.clone(), row, c.messages[row].text.clone())
                                        })
                                });
                            if let Some((name, row, original)) = restore {
                                self.account = ai;
                                self.chat = name;
                                self.draft = attempted_text.unwrap_or(original);
                                self.editing_message = Some(row);
                                self.focused_message = Some(row);
                            }
                        }
                        self.notify(format!("Could not {action}: {error}"), ctx);
                    }
                    UiEvent::Receipt {
                        chat,
                        ids,
                        read,
                        delivered,
                        failed,
                        group,
                    } => {
                        // WhatsApp can send a receipt from a linked JID that
                        // differs from the conversation's address. Fall back to
                        // the message id so the ticks still reach the right row.
                        let normalized = data::normalize_jid(&chat);
                        let target = self.accounts[ai].chats.iter().position(|c| {
                            c.peer_id.as_deref() == Some(chat.as_str())
                                || c.peer_id
                                    .as_deref()
                                    .is_some_and(|jid| data::normalize_jid(jid) == normalized)
                                || c.messages
                                    .iter()
                                    .any(|m| ids.iter().any(|id| same_message_id(&m.id, id)))
                        });
                        // If a receipt beat the send confirmation, remember it
                        // under the real id and apply it when that row appears.
                        let unmatched: Vec<(String, Delivery)> = if (read || delivered || failed)
                            && !ids.is_empty()
                        {
                            let state = if read {
                                Delivery::Read
                            } else if failed {
                                Delivery::Failed
                            } else {
                                Delivery::Delivered
                            };
                            ids.iter()
                                .filter(|id| {
                                    !self.accounts[ai].chats.iter().any(|c| {
                                        c.messages.iter().any(|m| same_message_id(&m.id, id))
                                    })
                                })
                                .map(|id| (id.split('@').next().unwrap_or(id).to_owned(), state))
                                .collect()
                        } else {
                            Vec::new()
                        };
                        if let Some(c) = target.map(|i| &mut self.accounts[ai].chats[i]) {
                            // A read ack also proves delivery, so advance in
                            // order: the second grey tick shows before the
                            // blue pair, and an older echo cannot undo it.
                            if read {
                                changed |=
                                    mark_delivery(&mut c.messages, &ids, Delivery::Delivered);
                                changed |= mark_delivery(&mut c.messages, &ids, Delivery::Read);
                            } else if delivered {
                                changed |=
                                    mark_delivery(&mut c.messages, &ids, Delivery::Delivered);
                            } else if failed {
                                changed |= mark_delivery(&mut c.messages, &ids, Delivery::Failed);
                            }
                            // Some phones send a chat-level ack with no ids.
                            // In a one-to-one chat that means every message we
                            // sent up to now has reached the recipient; in a
                            // group it would overstate a single person's read.
                            if ids.is_empty() && !group && (read || delivered) {
                                let target = if read {
                                    Delivery::Read
                                } else {
                                    Delivery::Delivered
                                };
                                for message in c.messages.iter_mut().filter(|m| m.outgoing) {
                                    let next = Delivery::advance(message.delivery, target);
                                    if next != message.delivery {
                                        message.delivery = next;
                                        changed = true;
                                    }
                                }
                            }
                        }
                        for (id, state) in unmatched {
                            let entry =
                                self.pending_receipts.entry(id).or_insert(Delivery::Pending);
                            *entry = Delivery::advance(*entry, state);
                        }
                        if self.pending_receipts.len() > 512 {
                            self.pending_receipts.clear();
                        }
                    }
                    UiEvent::Typing { chat, active } => {
                        if active {
                            self.typing = Some((chat, ctx.input(|i| i.time) + 4.0));
                        } else if self.typing.as_ref().is_some_and(|(jid, _)| jid == &chat) {
                            self.typing = None;
                        }
                        ctx.request_repaint();
                    }
                    UiEvent::ContactName { jid, name } => {
                        let cleaned = name.trim();
                        if cleaned.is_empty() {
                            continue;
                        }
                        let jid = data::normalize_jid(&jid);
                        let normalized = friendly_contact_name(Some(cleaned), &jid);
                        let account = &mut self.accounts[ai];
                        if account.contact_names.get(&jid) != Some(&normalized) {
                            account
                                .contact_names
                                .insert(jid.clone(), normalized.clone());
                            changed = true;
                        }
                        for c in &mut account.chats {
                            if c.peer_id.as_deref() == Some(jid.as_str()) && c.name != normalized {
                                let old = c.name.clone();
                                c.name = normalized.clone();
                                c.initials = initials_for(&c.name);
                                if self.account == ai && self.chat == old {
                                    self.chat = normalized.clone();
                                }
                                changed = true;
                            }
                        }
                    }
                }
                ctx.request_repaint();
            }
        }
        if changed {
            self.persist();
        }
    }

    fn qr_texture_for(&mut self, ai: usize, ctx: &Context, code: &str) -> Option<TextureHandle> {
        if let Some((cached, texture)) = self
            .wa_accounts
            .get(ai)
            .and_then(|w| w.as_ref())
            .and_then(|w| w.qr_texture.as_ref())
        {
            if cached == code {
                return Some(texture.clone());
            }
        }
        let qr = qrcode::QrCode::new(code).ok()?;
        let colors = qr.to_colors();
        let modules = qr.width();
        let scale = 4usize;
        // Phone scanners need the four-module white quiet zone around the
        // symbol; without it the edge modules read as background noise.
        let quiet = 4usize;
        let side = (modules + quiet * 2) * scale;
        let mut pixels = vec![255u8; side * side * 4];
        for (index, color) in colors.iter().enumerate() {
            if !matches!(color, qrcode::Color::Dark) {
                continue;
            }
            let x = (index % modules + quiet) * scale;
            let y = (index / modules + quiet) * scale;
            for dy in 0..scale {
                for dx in 0..scale {
                    let offset = (((y + dy) * side) + x + dx) * 4;
                    pixels[offset] = 0x0b;
                    pixels[offset + 1] = 0x14;
                    pixels[offset + 2] = 0x1a;
                }
            }
        }
        let image = egui::ColorImage::from_rgba_unmultiplied([side, side], &pixels);
        let texture = ctx.load_texture(
            format!("whatsapp-qr-{ai}"),
            image,
            egui::TextureOptions::NEAREST,
        );
        if let Some(wa) = self.wa_accounts.get_mut(ai).and_then(|w| w.as_mut()) {
            wa.qr_texture = Some((code.to_owned(), texture.clone()));
        }
        Some(texture)
    }

    /// The first thing the person sees: an empty, unpaired session with no
    /// account opened and a clear way to start or choose one.
    fn draw_empty_session(&mut self, ui: &mut Ui, rect: Rect, p: Palette) {
        let ctx = ui.ctx().clone();
        let header_h = 96.0;
        let header = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.min.y + header_h));
        ui.painter().rect_filled(header, 0.0, p.panel);
        draw_rule(
            ui.painter(),
            Pos2::new(rect.min.x, header.max.y),
            Pos2::new(rect.max.x, header.max.y),
            p,
        );
        ui.painter().text(
            Pos2::new(rect.min.x + 26.0, rect.min.y + 22.0),
            Align2::LEFT_TOP,
            "Carbon",
            FontId::proportional(20.0 * self.font_scale),
            p.text,
        );
        ui.painter().text(
            Pos2::new(rect.max.x - 26.0, rect.min.y + 26.0),
            Align2::RIGHT_TOP,
            "No account active",
            FontId::proportional(12.0 * self.font_scale),
            p.dim,
        );

        let entries: Vec<(usize, String, String, String)> = self
            .accounts
            .iter()
            .enumerate()
            .map(|(i, a)| {
                (
                    i,
                    one_line(&a.name),
                    a.kind.label().to_owned(),
                    a.initials.clone(),
                )
            })
            .collect();
        let whatsapp_index = self
            .accounts
            .iter()
            .position(|a| a.kind == AccountKind::WhatsApp);
        let scale = self.font_scale;

        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::top_down(Align::Center)),
        );
        child.add_space(96.0);
        child.vertical_centered(|ui| {
            chip_avatar(
                ui.painter(),
                Pos2::new(rect.center().x, rect.min.y + 148.0),
                30.0,
                p.accent_soft,
                p.accent,
                "?",
                scale,
            );
            ui.add_space(86.0);
            ui.label(
                RichText::new("No account is active")
                    .size(24.0 * scale)
                    .color(p.accent)
                    .strong(),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new("Nothing is opened until you choose an account.")
                    .size(15.0 * scale)
                    .color(p.text),
            );
            ui.label(
                RichText::new("Start a WhatsApp session, pick a saved account, or add a service.")
                    .color(p.secondary),
            );
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                if ui.button("Continue with WhatsApp").clicked() {
                    if let Some(i) = whatsapp_index {
                        self.activate_account(i);
                    } else {
                        self.add_whatsapp_account("", &ctx);
                    }
                }
                if ui.button("Choose an account").clicked() {
                    self.account_menu = true;
                    self.menu_opened_this_frame = true;
                }
                if ui.button("Add an account").clicked() {
                    self.open_account_settings(&ctx, false);
                }
            });
            ui.add_space(20.0);
            ui.label(RichText::new("Saved accounts").strong().color(p.text));
            if entries.is_empty() {
                ui.label(RichText::new("No accounts saved yet").color(p.dim));
            } else {
                ScrollArea::vertical().max_height(190.0).show(ui, |ui| {
                    for (i, name, service, initials) in entries {
                        let row = ui
                            .allocate_exact_size(
                                Vec2::new(ui.available_width().min(520.0), 46.0),
                                Sense::click(),
                            )
                            .0;
                        let fill = if ui.rect_contains_pointer(row) {
                            p.surface_hover
                        } else {
                            p.surface
                        };
                        ui.painter().rect_filled(row, CornerRadius::same(10), fill);
                        chip_avatar(
                            ui.painter(),
                            row.left_center() + Vec2::new(24.0, 0.0),
                            12.0,
                            p.accent_soft,
                            p.accent,
                            &initials,
                            scale,
                        );
                        let font = FontId::proportional(13.5 * scale);
                        let shown =
                            clipped_text(ui, &name, font.clone(), (row.width() - 150.0).max(40.0));
                        ui.painter().text(
                            Pos2::new(row.min.x + 46.0, row.center().y - 8.0),
                            Align2::LEFT_CENTER,
                            &shown,
                            font,
                            p.text,
                        );
                        ui.painter().text(
                            Pos2::new(row.min.x + 46.0, row.center().y + 10.0),
                            Align2::LEFT_CENTER,
                            &service,
                            FontId::proportional(11.0 * scale),
                            p.dim,
                        );
                        let button = Rect::from_center_size(
                            Pos2::new(row.max.x - 45.0, row.center().y),
                            Vec2::new(72.0, 30.0),
                        );
                        ui.painter()
                            .rect_filled(button, CornerRadius::same(8), p.accent_soft);
                        ui.painter().text(
                            button.center(),
                            Align2::CENTER_CENTER,
                            "Open",
                            FontId::proportional(12.5 * scale),
                            p.accent,
                        );
                        let clicked = ui
                            .interact(
                                button,
                                ui.scope_id().with(("open_empty_account", i)),
                                Sense::click(),
                            )
                            .clicked();
                        if clicked {
                            self.activate_account(i);
                        }
                    }
                });
            }
            ui.add_space(10.0);
            ui.label(
                RichText::new("Linking a phone happens inside the account you open.")
                    .small()
                    .color(p.dim),
            );
        });
    }

    fn draw_link_screen(&mut self, ui: &mut Ui, rect: Rect, p: Palette) {
        let ctx = ui.ctx().clone();
        let ai = self.account;
        ui.painter().rect_filled(rect, 0.0, p.chat);
        ui.add_space(30.0);
        let (code, status) = if let Some(wa) = self.wa_accounts.get(ai).and_then(|w| w.as_ref()) {
            (wa.qr.clone(), wa.status.clone())
        } else {
            (None, "WhatsApp not available".to_owned())
        };
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(&self.accounts[ai].name)
                    .size(24.0 * self.font_scale)
                    .color(p.accent)
                    .strong(),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new("Link your phone")
                    .size(18.0 * self.font_scale)
                    .color(p.text),
            );
            ui.add_space(10.0);
            ui.label(
                RichText::new("On your phone: WhatsApp → Linked Devices → Link a Device")
                    .color(p.secondary),
            );
            ui.add_space(18.0);
            match code
                .as_deref()
                .and_then(|c| self.qr_texture_for(ai, ui.ctx(), c))
            {
                Some(texture) => {
                    ui.add(
                        egui::Image::from_texture(&texture).fit_to_exact_size(Vec2::splat(256.0)),
                    );
                }
                None => {
                    ui.add_space(256.0);
                    ui.label(RichText::new("Waiting for a QR code…").color(p.dim));
                }
            }
            ui.add_space(12.0);
            ui.label(RichText::new(status).color(p.secondary));
            ui.add_space(8.0);
            if ui.button("Get a new code").clicked() {
                if let Some(wa) = self.wa_accounts.get_mut(ai).and_then(|w| w.as_mut()) {
                    wa.wa.relink();
                    clear_qr(wa);
                    wa.status = "Preparing a fresh link code…".to_owned();
                }
                ctx.request_repaint();
            }
            ui.horizontal(|ui| {
                if self.adding_whatsapp == Some(ai) && ui.button("Cancel adding").clicked() {
                    self.cancel_adding_whatsapp(&ctx);
                }
                if ui.button("Switch account").clicked() {
                    self.account_menu = true;
                }
            });
            ui.label(
                RichText::new("Codes refresh automatically while this window is open.")
                    .small()
                    .color(p.dim),
            );
        });
    }

    fn setup_style(&mut self, ctx: &Context) {
        let style_key = (self.theme, self.font_scale, self.cozy);
        if self.applied_theme == Some(style_key) {
            return;
        }
        self.applied_theme = Some(style_key);
        let p = self.theme.palette();
        apply_visuals(ctx, p, self.theme != ThemeChoice::Light);
        ctx.all_styles_mut(|style| {
            // Bigger, softer controls make the window feel less cramped.
            style.text_styles.insert(
                TextStyle::Body,
                FontId::proportional(14.0 * self.font_scale),
            );
            style.text_styles.insert(
                TextStyle::Button,
                FontId::proportional(13.5 * self.font_scale),
            );
            style.text_styles.insert(
                TextStyle::Small,
                FontId::proportional(11.5 * self.font_scale),
            );
            style.text_styles.insert(
                TextStyle::Heading,
                FontId::proportional(19.0 * self.font_scale),
            );
            style.spacing.button_padding = if self.cozy {
                Vec2::new(15.0, 9.0)
            } else {
                Vec2::new(9.0, 5.0)
            };
            style.spacing.item_spacing = Vec2::new(10.0, 8.0);
            let radius = if self.cozy { 12 } else { 6 };
            for widgets in [
                &mut style.visuals.widgets.noninteractive,
                &mut style.visuals.widgets.inactive,
                &mut style.visuals.widgets.hovered,
                &mut style.visuals.widgets.active,
            ] {
                widgets.corner_radius = CornerRadius::same(radius);
                widgets.bg_stroke = Stroke::NONE;
            }
            style.visuals.window_shadow = egui::Shadow::NONE;
            style.visuals.menu_corner_radius = CornerRadius::same(radius);
            style.visuals.window_corner_radius = CornerRadius::same(12);
            style.visuals.button_frame = self.cozy;
        });
    }

    fn p(&self) -> Palette {
        self.theme.palette()
    }

    /// Switching to another account is an explicit action; startup opens the
    /// saved WhatsApp session on its own.
    fn activate_account(&mut self, i: usize) {
        if i >= self.accounts.len() {
            self.session_active = false;
            return;
        }
        self.account = i;
        self.chat = first_chat_name(&self.accounts, i).unwrap_or_default();
        self.session_active = true;
        self.account_menu = false;
        self.focused_message = None;
        self.editing_message = None;
        self.draft.clear();
    }

    fn add_whatsapp_account(&mut self, name: &str, ctx: &Context) {
        let idx = self.accounts.len();
        let mut account = data::empty_whatsapp_account(idx);
        let typed = one_line(name.trim());
        if !typed.is_empty() {
            account.name = typed.to_owned();
            account.initials = initials_for(&account.name);
        }
        account.service_id = format!("whatsapp-{idx}-{}", now_secs());
        self.accounts.push(account);
        self.wa_accounts
            .push(Self::start_wa_for(&self.accounts[idx], idx));
        self.new_account_name.clear();
        self.adding_whatsapp = Some(idx);
        self.activate_account(idx);
        self.persist();
        self.settings_open = false;
        self.notify(
            "Account added — scan its code in the main window".to_owned(),
            ctx,
        );
    }

    fn chat(&self) -> Option<&Chat> {
        self.accounts[self.account]
            .chats
            .iter()
            .find(|c| c.name == self.chat)
    }

    fn chat_mut(&mut self) -> Option<&mut Chat> {
        let name = self.chat.clone();
        self.accounts[self.account]
            .chats
            .iter_mut()
            .find(|c| c.name == name)
    }

    fn visible_chats(&self) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let q = self.search.trim().to_lowercase();
        for ci in 0..self.accounts[self.account].chats.len() {
            let c = &self.accounts[self.account].chats[ci];
            let keep = match self.filter {
                Filter::All => true,
                Filter::Unread => c.unread > 0,
                Filter::Private => c.private,
                Filter::Favorites => c.favorite,
            } && (q.is_empty()
                || c.name.to_lowercase().contains(&q)
                || c.preview.to_lowercase().contains(&q));
            if keep {
                out.push((self.account, ci));
            }
        }
        out
    }

    /// Desktop conveniences from ZapFast/ZapZap: search, new chat, settings
    /// and sending without moving the mouse. Ctrl means Command on a Mac.
    fn handle_shortcuts(&mut self, ctx: &Context) {
        let ctrl = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command);
        if !ctrl {
            return;
        }
        let mut use_sidebar_search = false;
        let mut new_chat = false;
        let mut open_settings = false;
        let mut toggle_chat_search = false;
        ctx.input(|i| {
            if i.key_pressed(egui::Key::K) {
                use_sidebar_search = true;
            }
            if i.key_pressed(egui::Key::F) {
                if self.session_active && self.wa_paired(self.account) {
                    toggle_chat_search = true;
                } else {
                    use_sidebar_search = true;
                }
            }
            if i.key_pressed(egui::Key::N) {
                new_chat = true;
            }
            if i.key_pressed(egui::Key::S) {
                open_settings = true;
            }
        });
        if use_sidebar_search {
            self.message_search_open = false;
            ctx.memory_mut(|m| m.request_focus(egui::Id::unique("chat_search")));
        }
        if toggle_chat_search {
            self.message_search_open = !self.message_search_open;
            if self.message_search_open {
                ctx.memory_mut(|m| m.request_focus(egui::Id::unique("message_search_input")));
            }
        }
        if new_chat && self.session_active {
            self.new_chat_open = true;
        }
        if open_settings {
            self.settings_open = !self.settings_open;
        }
    }

    fn dismiss_overlays(&mut self, ctx: &Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.editing_message.take().is_some() {
                self.draft.clear();
            }
            self.account_menu = false;
            self.new_chat_open = false;
            self.attach_open = false;
            self.chat_menu_open = false;
            self.settings_open = false;
            self.emoji_open = false;
            self.message_search_open = false;
            self.rename_account = None;
            ctx.request_repaint();
        }
    }

    fn cancel_adding_whatsapp(&mut self, ctx: &Context) {
        let Some(idx) = self.adding_whatsapp else {
            return;
        };
        if idx >= self.accounts.len() || self.accounts[idx].kind != AccountKind::WhatsApp {
            self.adding_whatsapp = None;
            return;
        }
        let paired = self
            .wa_accounts
            .get(idx)
            .and_then(|w| w.as_ref())
            .is_some_and(|w| w.paired);
        if paired {
            self.adding_whatsapp = None;
            return;
        }
        if let Some(wa) = self.wa_accounts.get(idx).and_then(|w| w.as_ref()) {
            wa.wa.forget();
        }
        self.accounts.remove(idx);
        if idx < self.wa_accounts.len() {
            self.wa_accounts.remove(idx);
        }
        self.adding_whatsapp = None;
        // Cancelling a new link returns to the empty session rather than
        // silently opening whichever account used to be marked default.
        self.session_active = false;
        self.account = 0;
        self.chat.clear();
        self.account_menu = false;
        self.settings_open = false;
        self.new_chat_open = false;
        self.persist();
        self.notify("Account addition cancelled".to_owned(), ctx);
    }

    fn notify(&mut self, text: String, ctx: &Context) {
        if !self.accounts.get(self.account).is_some_and(|a| a.muted) {
            self.toast = Some((text, ctx.input(|i| i.time)));
        }
        ctx.request_repaint();
    }

    fn send(&mut self, kind: Option<MessageKind>, text: Option<String>, ctx: &Context) {
        let body = text
            .as_deref()
            .unwrap_or_else(|| self.draft.trim())
            .to_owned();
        if body.is_empty() && kind.is_none() {
            return;
        }
        // ZapFast's picker closes once a message is sent.
        self.emoji_open = false;
        let ai = self.account;
        if !self.accounts[ai].kind.is_whatsapp() {
            self.notify(
                format!(
                    "{} messages stay in the {} window.",
                    self.accounts[ai].kind.label(),
                    self.accounts[ai].kind.label()
                ),
                ctx,
            );
            return;
        }
        if !self.wa_paired(ai) {
            self.notify("Scan the QR code before sending messages".to_owned(), ctx);
            return;
        }
        // The composer doubles as the edit box: pressing Enter after choosing
        // Edit changes the sent message instead of adding a new one.
        if text.is_none() && kind.is_none() {
            if let Some(idx) = self.editing_message {
                let (jid, id) = match self.chat() {
                    Some(chat) => {
                        let msg = chat.messages.get(idx);
                        (
                            chat.peer_id.clone(),
                            msg.filter(|m| m.outgoing && !m.deleted)
                                .map(|m| m.id.clone()),
                        )
                    }
                    None => (None, None),
                };
                let Some(id) = id else {
                    self.editing_message = None;
                    self.notify("That message is no longer in this chat".to_owned(), ctx);
                    return;
                };
                if id.is_empty() || id.starts_with("local-") {
                    self.notify(
                        "Wait for the phone to confirm this message first".to_owned(),
                        ctx,
                    );
                    return;
                }
                let Some(jid) = jid else {
                    self.notify("Select a WhatsApp chat to edit messages".to_owned(), ctx);
                    return;
                };
                let result = self
                    .wa_accounts
                    .get(ai)
                    .and_then(|w| w.as_ref())
                    .ok_or_else(|| "WhatsApp is not available".to_owned())
                    .and_then(|wa| wa.wa.edit(&jid, &id, &body));
                match result {
                    Ok(()) => {
                        self.draft.clear();
                        self.editing_message = None;
                        self.focused_message = None;
                        self.persist();
                        self.notify("Saving edit…".to_owned(), ctx);
                    }
                    Err(err) => self.notify(format!("Could not edit: {err}"), ctx),
                }
                return;
            }
        }
        let kind = kind.unwrap_or(MessageKind::Text);
        let time = chrono_like_time();
        let now = ctx.input(|i| i.time);
        let local_id = format!(
            "local-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        );
        let jid = self.chat().and_then(|c| c.peer_id.clone());
        let (delivery, note) = match jid.as_deref() {
            Some(jid) => match self.wa_accounts.get(ai).and_then(|w| w.as_ref()) {
                Some(wa) => match wa.wa.send(jid, &body, &local_id) {
                    Ok(()) => (Delivery::Pending, "Sent through WhatsApp".to_owned()),
                    Err(err) => (Delivery::Failed, format!("Not sent: {err}")),
                },
                None => (Delivery::Failed, "WhatsApp is not available".to_owned()),
            },
            None => (
                Delivery::Failed,
                "Select a WhatsApp chat to send messages".to_owned(),
            ),
        };
        if let Some(c) = self.chat_mut() {
            let mut row = Message::text(&body, &time, true);
            row.id = local_id;
            row.timestamp = now_secs();
            row.delivery = delivery;
            row.kind = kind;
            row.born = now;
            c.messages.push(row);
            c.preview = if body.is_empty() {
                "Attachment".to_owned()
            } else {
                body
            };
            c.time = time;
        }
        self.draft.clear();
        self.focused_message = None;
        self.editing_message = None;
        self.attach_open = false;
        self.persist();
        if self.notifications {
            self.notify(note, ctx);
        }
    }

    fn logic(&mut self, ctx: &Context) {
        self.setup_style(ctx);
        self.dismiss_overlays(ctx);
        self.handle_shortcuts(ctx);
        self.handle_wa_events(ctx);
        let now = ctx.input(|i| i.time);
        let animating = self
            .accounts
            .iter()
            .flat_map(|a| &a.chats)
            .flat_map(|c| &c.messages)
            .any(|m| m.born > 0.0 && now - m.born < 0.55);
        let typing_live = self.typing.as_ref().is_some_and(|(_, until)| *until > now);
        // subtle ambient animation for account chips / toasts
        ctx.request_repaint_after(std::time::Duration::from_millis(
            if animating || typing_live { 33 } else { 500 },
        ));
        if !typing_live && self.typing.is_some() {
            self.typing = None;
        }

        if let Some(shot) = self.shot.as_mut() {
            shot.frames += 1;
            if shot.frames >= shot.target && !shot.requested {
                shot.requested = true;
                eprintln!("requesting screenshot to {}", shot.path);
                let path = shot.path.clone();
                ctx.request_screenshot(move |image| {
                    eprintln!("screenshot callback received");
                    let w = image.width() as u32;
                    let h = image.height() as u32;
                    let pixels = image.as_raw().to_vec();
                    if let Some(parent) = std::path::Path::new(&path).parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    match image::save_buffer_with_format(
                        &path,
                        &pixels,
                        w,
                        h,
                        image::ColorType::Rgba8,
                        image::ImageFormat::Png,
                    ) {
                        Ok(()) => eprintln!("saved screenshot to {path}"),
                        Err(err) => eprintln!("screenshot failed: {err}"),
                    }
                    std::process::exit(0);
                });
            }
            ctx.request_repaint();
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.menu_opened_this_frame = false;
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        let p = self.p();
        {
            let full = ui.available_rect_before_wrap();
            let divider = (full.width() * 0.36).clamp(250.0, 320.0);
            let left = Rect::from_min_max(full.min, Pos2::new(full.min.x + divider, full.max.y));
            let right = Rect::from_min_max(Pos2::new(left.max.x, full.min.y), full.max);
            ui.painter().rect_filled(full, 0.0, p.chat);
            if !self.session_active {
                self.draw_empty_session(ui, full, p);
            } else {
                ui.painter().rect_filled(left, 0.0, p.panel);
                draw_rule(
                    ui.painter(),
                    Pos2::new(left.max.x, full.min.y),
                    Pos2::new(left.max.x, full.max.y),
                    p,
                );

                let mut left_ui = ui.new_child(
                    UiBuilder::new()
                        .max_rect(left)
                        .layout(Layout::top_down(Align::Min)),
                );
                self.draw_sidebar(&mut left_ui, left, p);
                let mut right_ui = ui.new_child(
                    UiBuilder::new()
                        .max_rect(right)
                        .layout(Layout::top_down(Align::Min)),
                );
                match self.accounts[self.account].kind {
                    AccountKind::WhatsApp => {
                        let paired = self.wa_paired(self.account);
                        if paired {
                            self.draw_conversation(&mut right_ui, right, p);
                        } else {
                            self.draw_link_screen(&mut right_ui, right, p);
                        }
                    }
                    _ => self.draw_external_screen(&mut right_ui, right, p),
                }
            }
        }

        if self.settings_open {
            self.draw_settings(ctx);
        }
        if self.locked {
            self.draw_lock(ui);
        }
        self.draw_popups(ctx);
        self.draw_toast(ctx, p);
    }

    fn draw_sidebar(&mut self, ui: &mut Ui, rect: Rect, p: Palette) {
        let top_h = 96.0;
        let header = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.min.y + top_h));
        ui.painter().rect_filled(header, 0.0, p.panel);

        let me = &self.accounts[self.account];
        // On a narrow sidebar the account picker shrinks so the header icons
        // never sit on top of it.
        let picker_left = header.min.x + 10.0;
        let picker_right = (header.min.x + 170.0).min(header.max.x - 112.0);
        let picker = Rect::from_min_max(
            Pos2::new(picker_left, header.min.y + 38.0),
            Pos2::new(picker_right, header.min.y + 70.0),
        );
        let picker_click =
            ui.interact(picker, ui.scope_id().with("account_picker"), Sense::click());
        let picker_fill = if picker_click.hovered() {
            p.surface_hover
        } else {
            p.surface
        };
        ui.painter().rect_filled(
            Rect::from_min_max(
                Pos2::new(header.min.x + 52.0, header.min.y + 40.0),
                Pos2::new(picker_right - 4.0, header.min.y + 68.0),
            ),
            CornerRadius::same(10),
            picker_fill,
        );
        chip_avatar(
            ui.painter(),
            Pos2::new(header.min.x + 32.0, header.min.y + 54.0),
            18.0,
            me.avatar,
            p.accent,
            &me.initials,
            self.font_scale,
        );
        let name_room = (picker_right - header.min.x - 74.0).max(20.0);
        let chip_name = clipped_text(
            ui,
            &me.name,
            FontId::proportional(13.5 * self.font_scale),
            name_room,
        );
        ui.painter().text(
            Pos2::new(header.min.x + 62.0, header.min.y + 54.0),
            Align2::LEFT_CENTER,
            &chip_name,
            FontId::proportional(13.5 * self.font_scale),
            p.text,
        );
        ui.painter().text(
            Pos2::new(picker_right - 10.0, header.min.y + 54.0),
            Align2::CENTER_CENTER,
            "▾",
            FontId::proportional(12.0 * self.font_scale),
            p.accent,
        );
        if picker_click.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let _ = picker_click.clone().on_hover_text("Switch account");
        if picker_click.clicked() {
            self.account_menu = !self.account_menu;
            self.menu_opened_this_frame = self.account_menu;
        }
        ui.painter().text(
            Pos2::new(header.min.x + 60.0, header.min.y + 11.0),
            Align2::LEFT_TOP,
            "Carbon",
            FontId::proportional(20.0 * self.font_scale),
            p.text,
        );

        let icon_y = header.min.y + 54.0;
        let icon_pts = [
            header.max.x - 20.0,
            header.max.x - 56.0,
            header.max.x - 92.0,
        ];
        icon_plus(ui.painter(), Pos2::new(icon_pts[0], icon_y), p.secondary);
        icon_settings(
            ui.painter(),
            Pos2::new(icon_pts[1], icon_y),
            p.secondary,
            1.0,
        );
        icon_search(
            ui.painter(),
            Pos2::new(icon_pts[2], icon_y),
            p.secondary,
            6.0,
        );
        for (i, x) in icon_pts.iter().enumerate() {
            let r = Rect::from_center_size(Pos2::new(*x, icon_y), Vec2::splat(32.0));
            let resp = ui.interact(r, ui.scope_id().with(("top_icon", i)), Sense::click());
            if i == 0 {
                let _ = resp.clone().on_hover_text("Add account / start chat");
            } else if i == 1 {
                let _ = resp.clone().on_hover_text("Settings");
            } else {
                let _ = resp.clone().on_hover_text("Search chats");
            }
            if resp.clicked() {
                match i {
                    0 => self.new_chat_open = true,
                    1 => self.open_account_settings(ui.ctx(), false),
                    _ => ui
                        .ctx()
                        .memory_mut(|m| m.request_focus(egui::Id::unique("chat_search"))),
                }
            }
        }

        // Only a brand-new or unlinked account waits here. Returning accounts
        // keep their chat list; this panel asks the person to scan a code.
        if self.accounts[self.account].kind.is_whatsapp() && !self.wa_paired(self.account) {
            let body = Rect::from_min_max(Pos2::new(rect.min.x, header.max.y), rect.max);
            ui.painter().rect_filled(body, 0.0, p.panel);
            let center = body.center();
            let shield =
                Rect::from_center_size(center - Vec2::new(0.0, 58.0), Vec2::new(34.0, 30.0));
            ui.painter()
                .rect_filled(shield, CornerRadius::same(8), p.accent_soft);
            ui.painter().text(
                shield.center(),
                Align2::CENTER_CENTER,
                "!",
                FontId::proportional(20.0 * self.font_scale),
                p.accent,
            );
            ui.painter().text(
                center + Vec2::new(0.0, 4.0),
                Align2::CENTER_CENTER,
                "Not linked yet",
                FontId::proportional(17.0 * self.font_scale),
                p.text,
            );
            let detail = self
                .wa_accounts
                .get(self.account)
                .and_then(|w| w.as_ref())
                .map(|w| one_line(&w.status))
                .unwrap_or_else(|| "Opening WhatsApp…".to_owned());
            let detail_font = FontId::proportional(12.5 * self.font_scale);
            let detail = clipped_text(ui, &detail, detail_font.clone(), body.width() - 24.0);
            ui.painter().text(
                center + Vec2::new(0.0, 34.0),
                Align2::CENTER_CENTER,
                detail,
                detail_font,
                p.secondary,
            );
            ui.painter().text(
                center + Vec2::new(0.0, 58.0),
                Align2::CENTER_CENTER,
                "Scan the code on the right to link this account.",
                FontId::proportional(11.5 * self.font_scale),
                p.dim,
            );
            return;
        }

        let search_rect = Rect::from_min_max(
            Pos2::new(rect.min.x + 14.0, header.max.y + 10.0),
            Pos2::new(rect.max.x - 14.0, header.max.y + 48.0),
        );
        ui.painter()
            .rect_filled(search_rect, CornerRadius::same(11), p.surface);
        icon_search(
            ui.painter(),
            Pos2::new(search_rect.min.x + 21.0, search_rect.center().y),
            p.dim,
            6.0,
        );
        let mut field = search_rect.shrink2(Vec2::new(40.0, 2.0));
        field.min.x = search_rect.min.x + 38.0;
        ui.put(
            field,
            TextEdit::singleline(&mut self.search)
                .id(egui::Id::unique("chat_search"))
                .hint_text("Search")
                .frame(Frame::NONE)
                .text_color(p.text),
        );
        if !self.search.is_empty() {
            let clear = Rect::from_center_size(
                Pos2::new(search_rect.max.x - 20.0, search_rect.center().y),
                Vec2::splat(24.0),
            );
            if ui
                .interact(clear, ui.scope_id().with("clear_search"), Sense::click())
                .clicked()
            {
                self.search.clear();
            }
            ui.painter().text(
                clear.center(),
                Align2::CENTER_CENTER,
                "x",
                FontId::proportional(13.0),
                p.dim,
            );
        }

        let filter_y = search_rect.max.y + 14.0;
        let filters = [
            Filter::All,
            Filter::Unread,
            Filter::Private,
            Filter::Favorites,
        ];
        // Measure the real labels and share whatever room the sidebar has, so
        // the last chip never reaches into the conversation pane.
        let room = (rect.max.x - 14.0) - (rect.min.x + 16.0);
        let base_font_size = 12.5 * self.font_scale;
        let text_widths: Vec<f32> = filters
            .iter()
            .map(|f| text_width(ui, f.label(), FontId::proportional(base_font_size)))
            .collect();
        let padding = 22.0;
        let min_gap = 2.0;
        let gap_count = (filters.len() - 1) as f32;
        let text_sum: f32 = text_widths.iter().sum();
        let needed = text_sum + padding * filters.len() as f32 + min_gap * gap_count;
        let fit = if needed > room && text_sum > 0.0 {
            ((room - padding * filters.len() as f32 - min_gap * gap_count) / text_sum)
                .clamp(0.72, 1.0)
        } else {
            1.0
        };
        let filter_font = FontId::proportional(base_font_size * fit);
        let widths: Vec<f32> = text_widths.iter().map(|w| w * fit + padding).collect();
        let used: f32 = widths.iter().sum();
        let gap = if room > used {
            ((room - used) / gap_count).clamp(min_gap, 9.0)
        } else {
            0.0
        };
        let slack = (room - used - gap * gap_count).max(0.0);
        let mut x = rect.min.x + 16.0 + (slack * 0.5).min(8.0);
        for (f, width) in filters.iter().zip(widths) {
            let label = f.label();
            let r = Rect::from_min_max(
                Pos2::new(x, filter_y),
                Pos2::new(x + width, filter_y + 34.0),
            );
            let selected = self.filter == *f;
            ui.painter().rect_filled(
                r,
                CornerRadius::same(17),
                if selected { p.accent_soft } else { p.surface },
            );
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                filter_font.clone(),
                if selected { p.accent } else { p.secondary },
            );
            if ui
                .interact(r, ui.scope_id().with(("filter", f.label())), Sense::click())
                .clicked()
            {
                self.filter = *f;
            }
            x += width + gap;
        }

        let list_top = filter_y + 44.0;
        let row_h = 82.0_f32;
        ui.add_space((list_top - search_rect.max.y - 14.0).max(0.0));
        let chats = self.visible_chats();
        ScrollArea::vertical()
            .id_salt("chat_list")
            .auto_shrink(false)
            .show(ui, |ui| {
                for &(ai, ci) in &chats {
                    let c = &self.accounts[ai].chats[ci];
                    let (rect_row, resp) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), row_h),
                        Sense::click(),
                    );
                    let selected = c.name == self.chat;
                    if selected || resp.hovered() {
                        ui.painter().rect_filled(
                            rect_row,
                            0.0,
                            if selected { p.surface_hover } else { p.surface },
                        );
                    }
                    let cy = rect_row.center().y;
                    chip_avatar(
                        ui.painter(),
                        Pos2::new(rect_row.min.x + 36.0, cy),
                        22.0,
                        c.avatar,
                        if c.online { p.online } else { p.dim },
                        &c.initials,
                        self.font_scale,
                    );
                    let tx = rect_row.min.x + 74.0;
                    let name_font = FontId::proportional(14.5 * self.font_scale);
                    let time_font = FontId::proportional(11.0 * self.font_scale);
                    let time = one_line(&c.time);
                    let time_w = text_width(ui, &time, time_font.clone());
                    let name = clipped_text(
                        ui,
                        &c.name,
                        name_font.clone(),
                        (rect_row.max.x - 16.0 - time_w - 12.0 - tx).max(36.0),
                    );
                    ui.painter().text(
                        Pos2::new(tx, cy - 19.0),
                        Align2::LEFT_CENTER,
                        &name,
                        name_font,
                        p.text,
                    );
                    ui.painter().text(
                        Pos2::new(rect_row.max.x - 16.0, cy - 19.0),
                        Align2::RIGHT_CENTER,
                        &time,
                        time_font,
                        p.dim,
                    );
                    let preview_font = FontId::proportional(12.5 * self.font_scale);
                    let badge_room = if c.unread > 0 {
                        46.0
                    } else if c.favorite {
                        24.0
                    } else {
                        0.0
                    };
                    // WhatsApp shows the last outgoing message's ticks before its preview.
                    let list_status = c.messages.last().filter(|m| m.outgoing).map(|m| m.delivery);
                    let list_status_w = if list_status.is_some() {
                        17.0 * self.font_scale
                    } else {
                        0.0
                    };
                    let preview_x = tx + list_status_w;
                    let preview_raw = if self.hide_previews {
                        "Message hidden"
                    } else {
                        &c.preview
                    };
                    let preview = clipped_text(
                        ui,
                        preview_raw,
                        preview_font.clone(),
                        (rect_row.max.x - 16.0 - badge_room - preview_x).max(36.0),
                    );
                    ui.painter().text(
                        Pos2::new(preview_x, cy + 11.0),
                        Align2::LEFT_CENTER,
                        &preview,
                        preview_font,
                        p.secondary,
                    );
                    if let Some(delivery) = list_status {
                        draw_status_mark(
                            ui.painter(),
                            Pos2::new(tx + 7.0 * self.font_scale, cy + 11.0),
                            delivery,
                            self.font_scale * 0.82,
                            p,
                        );
                    }
                    if c.favorite {
                        ui.painter().text(
                            Pos2::new(rect_row.max.x - 18.0, cy + 11.0),
                            Align2::RIGHT_CENTER,
                            "*",
                            FontId::proportional(15.0),
                            p.accent,
                        );
                    }
                    if c.unread > 0 {
                        let badge = Rect::from_center_size(
                            Pos2::new(rect_row.max.x - 26.0, cy + 23.0),
                            Vec2::new(26.0, 20.0),
                        );
                        ui.painter()
                            .rect_filled(badge, CornerRadius::same(10), p.accent);
                        ui.painter().text(
                            badge.center(),
                            Align2::CENTER_CENTER,
                            c.unread.to_string(),
                            FontId::proportional(11.0),
                            p.on_accent,
                        );
                    }
                    if resp.clicked() {
                        self.account = ai;
                        self.chat = c.name.clone();
                        self.focused_message = None;
                        self.editing_message = None;
                        self.draft.clear();
                        if let Some(chat) = self.chat_mut() {
                            chat.unread = 0;
                        }
                    }
                }
                if chats.is_empty() {
                    let empty_hint = if self.accounts[self.account].kind.is_whatsapp() {
                        "No chats here yet"
                    } else {
                        "Open this service to see its chats"
                    };
                    ui.add_space(20.0);
                    ui.centered_and_justified(|ui| {
                        ui.label(RichText::new(empty_hint).color(p.secondary));
                    });
                }
            });
    }

    fn draw_conversation(&mut self, ui: &mut Ui, rect: Rect, p: Palette) {
        let header_h = 104.0;
        let header = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.min.y + header_h));
        ui.painter().rect_filled(header, 0.0, p.panel);

        if let Some(chat) = self.chat() {
            let name = chat.name.clone();
            let now = ui.ctx().input(|i| i.time);
            let typing = self.typing.as_ref().is_some_and(|(jid, until)| {
                *until > now && chat.peer_id.as_deref() == Some(jid.as_str())
            });
            let status = if typing {
                "typing".to_owned()
            } else {
                chat.status.clone()
            };
            let status_color = if typing {
                p.accent
                    .gamma_multiply(0.7 + 0.3 * (now * 4.0).sin().abs() as f32)
            } else {
                p.secondary
            };
            let avatar = chat.avatar;
            let online = chat.online;
            let initials = chat.initials.clone();
            chip_avatar(
                ui.painter(),
                Pos2::new(header.min.x + 40.0, header.center().y),
                24.0,
                avatar,
                if online { p.online } else { p.dim },
                &initials,
                self.font_scale,
            );
            let title_font = FontId::proportional(16.5 * self.font_scale);
            let title_room = (header.width() - 220.0).max(70.0);
            let title = clipped_text(ui, &name, title_font.clone(), title_room);
            ui.painter().text(
                Pos2::new(header.min.x + 80.0, header.min.y + 38.0),
                Align2::LEFT_CENTER,
                &title,
                title_font,
                p.text,
            );
            let status_font = FontId::proportional(12.0 * self.font_scale);
            // Keep the animated dots in the same text run: drawing them at a
            // fixed x would sit on top of a longer status line.
            let status = if typing {
                let dots = ((now * 3.0) as usize % 3) + 1;
                format!("{}{}", status, ".".repeat(dots))
            } else {
                status
            };
            let status_line = clipped_text(ui, &status, status_font.clone(), title_room);
            ui.painter().text(
                Pos2::new(header.min.x + 80.0, header.min.y + 66.0),
                Align2::LEFT_CENTER,
                &status_line,
                status_font,
                status_color,
            );
            let icons = [header.max.x - 106.0, header.max.x - 60.0];
            icon_search(
                ui.painter(),
                Pos2::new(icons[0], header.center().y),
                p.secondary,
                6.5,
            );
            icon_menu(
                ui.painter(),
                Pos2::new(icons[1], header.center().y),
                p.secondary,
            );
            for (i, x) in icons.iter().enumerate() {
                let r = Rect::from_center_size(Pos2::new(*x, header.center().y), Vec2::splat(40.0));
                if ui
                    .interact(r, ui.scope_id().with(("head_icon", i)), Sense::click())
                    .clicked()
                {
                    if i == 0 {
                        self.message_search_open = !self.message_search_open;
                        if self.message_search_open {
                            ui.memory_mut(|m| {
                                m.request_focus(egui::Id::unique("message_search_input"))
                            });
                        } else {
                            self.message_search.clear();
                        }
                    } else {
                        self.chat_menu_open = true;
                    }
                }
            }
        }
        draw_rule(
            ui.painter(),
            Pos2::new(rect.min.x, header.max.y),
            Pos2::new(rect.max.x, header.max.y),
            p,
        );

        let composer_h = 100.0;
        let composer = Rect::from_min_max(Pos2::new(rect.min.x, rect.max.y - composer_h), rect.max);
        ui.painter().rect_filled(composer, 0.0, p.chat);
        draw_rule(
            ui.painter(),
            Pos2::new(rect.min.x, composer.min.y),
            Pos2::new(rect.max.x, composer.min.y),
            p,
        );

        let search_h = if self.message_search_open { 46.0 } else { 0.0 };
        if self.message_search_open {
            let bar = Rect::from_min_max(
                Pos2::new(rect.min.x, header.max.y),
                Pos2::new(rect.max.x, header.max.y + search_h),
            );
            self.draw_message_search(ui, bar, p);
        }
        let chat_area = Rect::from_min_max(
            Pos2::new(rect.min.x, header.max.y + search_h),
            Pos2::new(rect.max.x, composer.min.y),
        );
        let mut area_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(chat_area)
                .layout(Layout::top_down(Align::Min)),
        );
        if self.wallpaper {
            draw_doodles(area_ui.painter(), chat_area, p);
        }
        self.draw_messages(&mut area_ui, chat_area, p);

        self.draw_composer(ui, composer, p);
    }

    /// A search bar for the open conversation, separate from the chat list.
    fn draw_message_search(&mut self, ui: &mut Ui, rect: Rect, p: Palette) {
        ui.painter().rect_filled(rect, 0.0, p.surface);
        draw_rule(
            ui.painter(),
            Pos2::new(rect.min.x, rect.max.y),
            Pos2::new(rect.max.x, rect.max.y),
            p,
        );
        icon_search(
            ui.painter(),
            Pos2::new(rect.min.x + 26.0, rect.center().y),
            p.dim,
            6.0,
        );
        let field = Rect::from_min_max(
            Pos2::new(rect.min.x + 44.0, rect.min.y + 5.0),
            Pos2::new(rect.max.x - 140.0, rect.max.y - 5.0),
        );
        ui.put(
            field,
            TextEdit::singleline(&mut self.message_search)
                .id(egui::Id::unique("message_search_input"))
                .hint_text("Find in this chat")
                .frame(Frame::NONE)
                .text_color(p.text),
        );
        let count = self
            .chat()
            .map(|chat| {
                chat.messages
                    .iter()
                    .filter(|message| message_matches(message, &self.message_search))
                    .count()
            })
            .unwrap_or(0);
        let summary = if self.message_search.trim().is_empty() {
            "Ctrl+F to search".to_owned()
        } else {
            format!("{count} found")
        };
        ui.painter().text(
            Pos2::new(rect.max.x - 46.0, rect.center().y),
            Align2::RIGHT_CENTER,
            summary,
            FontId::proportional(11.5 * self.font_scale),
            p.secondary,
        );
        let close = Rect::from_center_size(
            Pos2::new(rect.max.x - 18.0, rect.center().y),
            Vec2::splat(26.0),
        );
        if ui
            .interact(
                close,
                ui.scope_id().with("close_message_search"),
                Sense::click(),
            )
            .clicked()
        {
            self.message_search_open = false;
            self.message_search.clear();
        }
        ui.painter().text(
            close.center(),
            Align2::CENTER_CENTER,
            "x",
            FontId::proportional(13.0),
            p.dim,
        );
    }

    fn draw_messages(&mut self, ui: &mut Ui, rect: Rect, p: Palette) {
        let max_bw = (rect.width() * 0.62).clamp(200.0, 400.0);
        let font = FontId::proportional(14.0 * self.font_scale);
        let messages: Vec<Message> = self.chat().map(|c| c.messages.clone()).unwrap_or_default();
        let name = self.chat.clone();
        let query = if self.message_search_open {
            self.message_search.clone()
        } else {
            String::new()
        };
        ScrollArea::vertical()
            .id_salt(("messages", &name))
            .stick_to_bottom(true)
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.add_space(18.0);
                let now = ui.ctx().input(|i| i.time);
                for (i, msg) in messages.iter().enumerate() {
                    let matches_search = message_matches(msg, &query);
                    let detail = message_detail(msg);
                    // New rows ease upward into place; saved rows (born == 0)
                    // are already settled and draw normally.
                    let (progress, slide): (f32, f32) = if msg.born > 0.0 {
                        let t = ((now - msg.born).max(0.0) / 0.28).min(1.0) as f32;
                        (1.0 - (1.0 - t).powi(3), (1.0 - t) * 14.0)
                    } else {
                        (1.0, 0.0)
                    };
                    let dimmed = if matches_search { 1.0 } else { 0.42 };
                    let alpha = (0.25 + 0.75 * progress) * dimmed;
                    let text_color = p.text.gamma_multiply(alpha);
                    // Leave room for the time and the delivery mark so the
                    // status never sits on top of the message text.
                    let time_font = FontId::proportional(10.5 * self.font_scale);
                    let status_w = if msg.outgoing {
                        status_width(msg.delivery, self.font_scale)
                    } else {
                        0.0
                    };
                    let time_w = text_width(ui, &msg.time, time_font.clone());
                    let edited_font = FontId::proportional(9.5 * self.font_scale);
                    let edited_w = if msg.edited && !msg.deleted {
                        text_width(ui, "Edited", edited_font.clone()) + 8.0
                    } else {
                        0.0
                    };
                    let reserve = (time_w + status_w + edited_w + 26.0).min(max_bw - 24.0);
                    let (galley, bw) = ui.fonts_mut(|fonts| {
                        let plain =
                            fonts.layout_no_wrap(detail.body.clone(), font.clone(), text_color);
                        let plain_width = plain.rect.width();
                        if plain_width <= max_bw - reserve {
                            (plain, (plain_width + reserve).max(72.0))
                        } else {
                            let wrapped = fonts.layout(
                                detail.body.clone(),
                                font.clone(),
                                text_color,
                                max_bw - reserve,
                            );
                            let w = (wrapped.rect.width() + reserve).min(max_bw);
                            (wrapped, w.max(88.0))
                        }
                    });
                    let extra = detail.extra_height;
                    let bubble_h = galley.rect.height() + extra + 40.0;
                    let height = bubble_h + 18.0;
                    let (row, mut resp) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), height),
                        Sense::click(),
                    );
                    if msg.outgoing {
                        resp = resp.on_hover_text(msg.delivery.label());
                    }
                    let paint = ui.painter_at(row);
                    let bx = if msg.outgoing {
                        row.max.x - 20.0 - bw
                    } else {
                        row.min.x + 20.0
                    };
                    let by = row.min.y + 5.0 + slide;
                    let bubble = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(bw, bubble_h));
                    let fill = if msg.outgoing {
                        p.bubble_out
                    } else {
                        p.bubble_in
                    }
                    .gamma_multiply((0.45 + 0.55 * progress) * dimmed);
                    paint.rect_filled(bubble, CornerRadius::same(11), fill);
                    if !msg.outgoing {
                        paint.add(Shape::convex_polygon(
                            vec![
                                Pos2::new(bubble.min.x + 1.0, bubble.min.y + 12.0),
                                Pos2::new(bubble.min.x - 5.0, bubble.min.y + 18.0),
                                Pos2::new(bubble.min.x + 1.0, bubble.min.y + 21.0),
                            ],
                            fill,
                            Stroke::NONE,
                        ));
                    } else {
                        paint.add(Shape::convex_polygon(
                            vec![
                                Pos2::new(bubble.max.x - 1.0, bubble.max.y - 12.0),
                                Pos2::new(bubble.max.x + 5.0, bubble.max.y - 18.0),
                                Pos2::new(bubble.max.x - 1.0, bubble.max.y - 21.0),
                            ],
                            fill,
                            Stroke::NONE,
                        ));
                    }
                    if self.focused_message == Some(i) {
                        paint.rect_stroke(
                            bubble,
                            CornerRadius::same(11),
                            Stroke::new(1.5, p.accent),
                            egui::StrokeKind::Outside,
                        );
                    } else if !query.is_empty() && matches_search {
                        paint.rect_stroke(
                            bubble,
                            CornerRadius::same(11),
                            Stroke::new(2.0, p.accent),
                            egui::StrokeKind::Outside,
                        );
                    }

                    let text_y = by + 13.0 + detail.top_offset;
                    paint.galley(Pos2::new(bx + 14.0, text_y), galley, text_color);
                    match &msg.kind {
                        MessageKind::Voice { seconds } => {
                            let cx = bx + 28.0;
                            let cy = text_y + 10.0;
                            paint.circle_filled(Pos2::new(cx, cy), 8.0, p.accent_soft);
                            if self.playing_voice == Some(i) {
                                paint.add(Shape::rect_filled(
                                    Rect::from_center_size(Pos2::new(cx, cy), Vec2::splat(8.0)),
                                    0.0,
                                    p.accent,
                                ));
                            } else {
                                paint.add(Shape::convex_polygon(
                                    vec![
                                        Pos2::new(cx - 3.0, cy - 5.0),
                                        Pos2::new(cx + 5.0, cy),
                                        Pos2::new(cx - 3.0, cy + 5.0),
                                    ],
                                    p.accent,
                                    Stroke::NONE,
                                ));
                            }
                            let bars = 12;
                            for b in 0..bars {
                                let h = 4.0 + ((b * 7 + i * 3) % 11) as f32;
                                paint.line_segment(
                                    [
                                        Pos2::new(cx + 16.0 + b as f32 * 4.0, cy - h * 0.5),
                                        Pos2::new(cx + 16.0 + b as f32 * 4.0, cy + h * 0.5),
                                    ],
                                    Stroke::new(1.5, p.secondary),
                                );
                            }
                            let _ = seconds;
                        }
                        MessageKind::Link { .. } => {
                            paint.rect_filled(
                                Rect::from_min_max(
                                    Pos2::new(bx + 12.0, text_y - 2.0),
                                    Pos2::new(bx + bw - 12.0, text_y + 8.0),
                                ),
                                1.0,
                                p.accent_soft,
                            );
                        }
                        MessageKind::Image { .. } => {
                            paint.rect_filled(
                                Rect::from_min_max(
                                    Pos2::new(bx + 12.0, text_y - 2.0),
                                    Pos2::new(bx + bw - 12.0, text_y + 44.0),
                                ),
                                CornerRadius::same(4),
                                p.accent_soft,
                            );
                        }
                        _ => {}
                    }
                    if let Some(quote) = &msg.reply {
                        let qy = by + 10.0;
                        paint.rect_filled(
                            Rect::from_min_max(
                                Pos2::new(bx + 11.0, qy),
                                Pos2::new(bx + bw - 11.0, qy + 24.0),
                            ),
                            CornerRadius::same(4),
                            p.accent_soft,
                        );
                        paint.text(
                            Pos2::new(bx + 16.0, qy + 3.0),
                            Align2::LEFT_TOP,
                            quote.chars().take(42).collect::<String>(),
                            FontId::proportional(10.0 * self.font_scale),
                            p.accent,
                        );
                    }
                    paint.text(
                        Pos2::new(bubble.max.x - 12.0 - status_w, bubble.max.y - 18.0),
                        Align2::RIGHT_CENTER,
                        &msg.time,
                        time_font,
                        p.dim,
                    );
                    if msg.edited && !msg.deleted {
                        paint.text(
                            Pos2::new(bubble.max.x - 18.0 - status_w - time_w, bubble.max.y - 18.0),
                            Align2::RIGHT_CENTER,
                            "Edited",
                            edited_font,
                            p.dim,
                        );
                    }
                    if msg.outgoing {
                        draw_status_mark(
                            &paint,
                            Pos2::new(bubble.max.x - 10.0 - status_w * 0.5, bubble.max.y - 18.0),
                            msg.delivery,
                            self.font_scale,
                            p,
                        );
                    }
                    if let Some(reaction) = &msg.reaction {
                        let chip = Rect::from_center_size(
                            Pos2::new(
                                if msg.outgoing {
                                    bubble.min.x + 2.0
                                } else {
                                    bubble.max.x - 2.0
                                },
                                bubble.max.y - 1.0,
                            ),
                            Vec2::new(36.0, 22.0),
                        );
                        paint.rect_filled(chip, CornerRadius::same(11), p.accent_soft);
                        paint.text(
                            chip.center(),
                            Align2::CENTER_CENTER,
                            reaction,
                            FontId::proportional(12.0),
                            p.accent,
                        );
                    }
                    if resp.clicked() {
                        self.focused_message = Some(i);
                        if matches!(msg.kind, MessageKind::Voice { .. }) {
                            self.playing_voice = if self.playing_voice == Some(i) {
                                None
                            } else {
                                Some(i)
                            };
                        }
                    }
                }
                ui.add_space(8.0);
            });
    }

    fn draw_composer(&mut self, ui: &mut Ui, rect: Rect, p: Palette) {
        let cy = rect.min.y + 40.0;
        let icon_x = rect.min.x + 34.0;
        icon_plus(ui.painter(), Pos2::new(icon_x, cy), p.secondary);
        if ui
            .interact(
                Rect::from_center_size(Pos2::new(icon_x, cy), Vec2::splat(42.0)),
                ui.scope_id().with("attach"),
                Sense::click(),
            )
            .clicked()
        {
            self.attach_open = !self.attach_open;
        }
        let emoji_x = rect.min.x + 74.0;
        ui.painter()
            .circle_stroke(Pos2::new(emoji_x, cy), 8.0, Stroke::new(1.5, p.secondary));
        ui.painter()
            .circle_filled(Pos2::new(emoji_x - 3.0, cy - 2.0), 1.0, p.secondary);
        ui.painter()
            .circle_filled(Pos2::new(emoji_x + 3.0, cy - 2.0), 1.0, p.secondary);
        if ui
            .interact(
                Rect::from_center_size(Pos2::new(emoji_x, cy), Vec2::splat(38.0)),
                ui.scope_id().with("emoji"),
                Sense::click(),
            )
            .clicked()
        {
            self.emoji_open = !self.emoji_open;
            self.emoji_query.clear();
        }

        let input = Rect::from_min_max(
            Pos2::new(rect.min.x + 96.0, cy - 24.0),
            Pos2::new(rect.max.x - 78.0, cy + 24.0),
        );
        ui.painter()
            .rect_filled(input, CornerRadius::same(14), p.surface);
        let field = input.shrink2(Vec2::new(30.0, 2.0));
        let edit = TextEdit::singleline(&mut self.draft)
            .id(egui::Id::unique("composer_text"))
            .hint_text(if self.editing_message.is_some() {
                "Edit this message, then press Enter to save"
            } else {
                "Type a message"
            })
            .frame(Frame::NONE)
            .text_color(p.text);
        let response = ui.put(field, edit);
        let (enter, ctrl_enter) = ui.input(|i| {
            let ctrl = i.modifiers.ctrl || i.modifiers.command;
            (
                i.key_pressed(egui::Key::Enter) && !ctrl,
                i.key_pressed(egui::Key::Enter) && ctrl,
            )
        });
        if response.has_focus()
            && ((enter && self.enter_sends) || (ctrl_enter && !self.enter_sends))
        {
            self.send(None, None, ui.ctx());
        }
        let send_c = Pos2::new(rect.max.x - 42.0, cy);
        ui.painter().circle_filled(send_c, 19.0, p.accent);
        ui.painter().add(Shape::convex_polygon(
            vec![
                Pos2::new(send_c.x - 4.0, send_c.y - 6.0),
                Pos2::new(send_c.x + 6.0, send_c.y),
                Pos2::new(send_c.x - 4.0, send_c.y + 6.0),
            ],
            p.on_accent,
            Stroke::NONE,
        ));
        if ui
            .interact(
                Rect::from_center_size(send_c, Vec2::splat(48.0)),
                ui.scope_id().with("send"),
                Sense::click(),
            )
            .clicked()
        {
            self.send(None, None, ui.ctx());
        }
        ui.painter().text(
            Pos2::new(rect.min.x + 96.0, rect.min.y + 80.0),
            Align2::LEFT_CENTER,
            if self.editing_message.is_some() {
                "Enter saves the edit  ·  Esc cancels  ·  Ctrl+F find in chat"
            } else {
                "Enter sends  ·  Ctrl+F find in chat  ·  Ctrl+N new chat  ·  Ctrl+S settings"
            },
            FontId::proportional(10.5 * self.font_scale),
            p.dim,
        );

        if let Some(idx) = self.focused_message {
            let bar = Rect::from_min_max(
                Pos2::new(rect.min.x + 12.0, rect.min.y - 46.0),
                Pos2::new(
                    (rect.max.x - 12.0).min(rect.min.x + 540.0),
                    rect.min.y - 8.0,
                ),
            );
            ui.painter()
                .rect_filled(bar, CornerRadius::same(12), p.surface_hover);
            let outgoing = self
                .chat()
                .and_then(|chat| chat.messages.get(idx))
                .is_some_and(|message| message.outgoing);
            let labels = message_action_labels(outgoing);
            let item_w = ((bar.width() - 16.0) / labels.len() as f32).clamp(1.0, 64.0);
            for (i, label) in labels.iter().enumerate() {
                let start = bar.min.x + 8.0 + i as f32 * item_w;
                let r = Rect::from_min_max(
                    Pos2::new(start, bar.min.y + 5.0),
                    Pos2::new(start + item_w - 4.0, bar.max.y - 5.0),
                );
                if ui
                    .interact(r, ui.scope_id().with(("msg_action", i)), Sense::click())
                    .clicked()
                {
                    self.message_action(i, ui.ctx());
                }
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    *label,
                    FontId::proportional(11.5 * self.font_scale),
                    p.text,
                );
            }
            if let Some(delivery) = self
                .chat()
                .and_then(|c| c.messages.get(idx))
                .filter(|m| m.outgoing)
                .map(|m| m.delivery)
            {
                draw_status_mark(
                    ui.painter(),
                    Pos2::new(bar.min.x + 414.0, bar.center().y),
                    delivery,
                    self.font_scale * 0.9,
                    p,
                );
                ui.painter().text(
                    Pos2::new(bar.min.x + 428.0, bar.center().y),
                    Align2::LEFT_CENTER,
                    delivery.label(),
                    FontId::proportional(11.5 * self.font_scale),
                    p.secondary,
                );
            }
        }
    }

    fn message_action(&mut self, action: usize, ctx: &Context) {
        let Some(idx) = self.focused_message else {
            return;
        };
        let Some(snapshot) = self.chat().cloned() else {
            return;
        };
        let Some(msg) = snapshot.messages.get(idx).cloned() else {
            self.focused_message = None;
            return;
        };
        let labels = message_action_labels(msg.outgoing);
        let Some(label) = labels.get(action).copied() else {
            return;
        };
        // Forwarding must go to a different linked WhatsApp chat. A local copy
        // in an external-service account (or the same chat) is not a forward.
        let forward_target = if label == "Forward" {
            let current = self.account;
            (0..self.accounts.len())
                .skip(current + 1)
                .chain(0..current)
                .find(|&i| {
                    i != current
                        && self.accounts[i].kind.is_whatsapp()
                        && self.wa_paired(i)
                        && first_chat_name(&self.accounts, i).is_some()
                })
        } else {
            None
        };
        match label {
            "Reply" => {
                self.draft = format!("> {}\n", msg.text.chars().take(48).collect::<String>());
                ctx.memory_mut(|m| m.request_focus(egui::Id::unique("composer_text")));
            }
            "React" => {
                let reaction = if msg.reaction.is_some() {
                    None
                } else {
                    Some("♥".to_owned())
                };
                if let Some(row) = self.chat_mut().and_then(|chat| chat.messages.get_mut(idx)) {
                    row.reaction = reaction;
                }
            }
            "Copy" => {
                ctx.copy_text(msg.text.clone());
                self.notify("Copied to clipboard".to_owned(), ctx);
            }
            "Forward" => {
                if msg.text.trim().is_empty() {
                    self.notify("Only text messages can be forwarded".to_owned(), ctx);
                } else if let Some(next) = forward_target {
                    self.account = next;
                    self.chat = first_chat_name(&self.accounts, next).unwrap_or_default();
                    let target = self.chat.clone();
                    self.send(None, Some(msg.text), ctx);
                    self.notify(format!("Forwarded to {target}"), ctx);
                } else {
                    self.notify(
                        "No other linked WhatsApp chat to forward to".to_owned(),
                        ctx,
                    );
                }
            }
            "Edit" => {
                if msg.deleted {
                    self.notify("A deleted message cannot be edited".to_owned(), ctx);
                    return;
                }
                if msg.id.is_empty() || msg.id.starts_with("local-") {
                    self.notify(
                        "Wait for the phone to confirm this message first".to_owned(),
                        ctx,
                    );
                    return;
                }
                self.editing_message = Some(idx);
                self.draft = msg.text.clone();
                self.focused_message = Some(idx);
                ctx.memory_mut(|m| m.request_focus(egui::Id::unique("composer_text")));
                self.notify("Editing message — press Enter to save".to_owned(), ctx);
                return;
            }
            "Delete" => {
                if msg.deleted {
                    self.notify("This message is already deleted".to_owned(), ctx);
                    return;
                }
                if self.accounts[self.account].kind.is_whatsapp() && self.wa_paired(self.account) {
                    if msg.id.is_empty() || msg.id.starts_with("local-") {
                        self.notify(
                            "Wait for the phone to confirm this message first".to_owned(),
                            ctx,
                        );
                        return;
                    }
                    let Some(jid) = snapshot.peer_id.clone() else {
                        self.notify("Select a WhatsApp chat to delete messages".to_owned(), ctx);
                        return;
                    };
                    let result = self
                        .wa_accounts
                        .get(self.account)
                        .and_then(|w| w.as_ref())
                        .ok_or_else(|| "WhatsApp is not available".to_owned())
                        .and_then(|wa| wa.wa.revoke(&jid, &msg.id));
                    match result {
                        Ok(()) => self.notify("Deleting for everyone…".to_owned(), ctx),
                        Err(err) => self.notify(format!("Could not delete: {err}"), ctx),
                    }
                    self.focused_message = None;
                    return;
                }
                if let Some(chat) = self.chat_mut() {
                    if idx < chat.messages.len() {
                        chat.messages.remove(idx);
                    }
                }
                self.notify("Message deleted on this device".to_owned(), ctx);
            }
            "Hide" => {
                if let Some(chat) = self.chat_mut() {
                    if idx < chat.messages.len() {
                        chat.messages.remove(idx);
                    }
                }
                self.notify("Message hidden on this device".to_owned(), ctx);
            }
            _ => return,
        }
        self.persist();
        self.focused_message = None;
    }

    fn draw_popups(&mut self, ctx: &Context) {
        let p = self.p();
        if self.emoji_open {
            let mut open = self.emoji_open;
            let query = self.emoji_query.trim().to_lowercase();
            Window::new("Emoji")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .anchor(Align2::LEFT_BOTTOM, Vec2::new(70.0, -138.0))
                .default_size([320.0, 250.0])
                .show(ctx, |ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.emoji_query)
                            .hint_text("Find an emoji (try smile or heart)"),
                    );
                    ui.add_space(4.0);
                    if !query.is_empty()
                        && !EMOJI
                            .iter()
                            .any(|(_, name, words)| emoji_matches(name, words, &query))
                    {
                        ui.small("No emoji found. Try another word.");
                    }
                    ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for &(glyph, name, words) in EMOJI {
                                if !emoji_matches(name, words, &query) {
                                    continue;
                                }
                                let label = format!("{glyph} :{name}:");
                                if ui.button(label).on_hover_text(name).clicked() {
                                    self.draft.push_str(glyph);
                                    self.draft.push(' ');
                                }
                            }
                        });
                    });
                    ui.small("Clicking an emoji keeps the picker open until you send.");
                });
            self.emoji_open = open;
        }
        if self.account_menu {
            let mut open = self.account_menu;
            let mut close_requested = false;
            let menu_rect = Window::new("Accounts")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .title_bar(false)
                // Keep the account chip visible so it can be clicked again.
                .anchor(Align2::LEFT_TOP, Vec2::new(10.0, 76.0))
                .fixed_size([242.0, 292.0 + self.accounts.len() as f32 * 50.0])
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Accounts").strong());
                        if ui.button("Close").clicked() {
                            close_requested = true;
                        }
                    });
                    ui.add_space(4.0);
                    for i in 0..self.accounts.len() {
                        let name = one_line(&self.accounts[i].name);
                        let service = self.accounts[i].kind.label();
                        let initials = self.accounts[i].initials.clone();
                        let avatar = self.accounts[i].avatar;
                        let (r, resp) =
                            ui.allocate_exact_size(Vec2::new(226.0, 48.0), Sense::click());
                        if i == self.account {
                            ui.painter()
                                .rect_filled(r, CornerRadius::same(9), p.surface_hover);
                        }
                        chip_avatar(
                            ui.painter(),
                            r.left_center() + Vec2::new(24.0, 0.0),
                            14.0,
                            avatar,
                            p.accent,
                            &initials,
                            self.font_scale,
                        );
                        ui.painter().text(
                            r.left_center() + Vec2::new(48.0, -8.0),
                            Align2::LEFT_CENTER,
                            &name,
                            FontId::proportional(13.5 * self.font_scale),
                            p.text,
                        );
                        ui.painter().text(
                            r.left_center() + Vec2::new(48.0, 10.0),
                            Align2::LEFT_CENTER,
                            service,
                            FontId::proportional(11.0 * self.font_scale),
                            p.dim,
                        );
                        if resp.clicked() {
                            self.activate_account(i);
                            close_requested = true;
                        }
                    }
                    ui.add_space(8.0);
                    ui.small("Other messaging services");
                    let mut quick_service: Option<AccountKind> = None;
                    ui.horizontal_wrapped(|ui| {
                        for kind in AccountKind::EXTERNAL {
                            if ui.small_button(kind.label()).clicked() {
                                quick_service = Some(kind);
                            }
                        }
                    });
                    if let Some(kind) = quick_service {
                        let url = kind.default_url().to_owned();
                        self.add_service_account(kind, &url, ctx);
                        close_requested = true;
                    }
                    ui.add_space(6.0);
                    let (add_rect, add_resp) =
                        ui.allocate_exact_size(Vec2::new(226.0, 38.0), Sense::click());
                    ui.painter()
                        .rect_filled(add_rect, CornerRadius::same(9), p.surface);
                    ui.painter().text(
                        add_rect.center(),
                        Align2::CENTER_CENTER,
                        "+  Add account",
                        FontId::proportional(13.0 * self.font_scale),
                        p.accent,
                    );
                    if add_resp.clicked() {
                        close_requested = true;
                        self.open_account_settings(ctx, true);
                    }
                    ui.add_space(6.0);
                    let (manage_rect, manage_resp) =
                        ui.allocate_exact_size(Vec2::new(226.0, 34.0), Sense::click());
                    ui.painter()
                        .rect_filled(manage_rect, CornerRadius::same(9), p.surface);
                    ui.painter().text(
                        manage_rect.center(),
                        Align2::CENTER_CENTER,
                        "Manage all accounts",
                        FontId::proportional(12.5 * self.font_scale),
                        p.text,
                    );
                    if manage_resp.clicked() {
                        close_requested = true;
                        self.open_account_settings(ctx, false);
                    }
                    let mute_label = if self.accounts[self.account].muted {
                        "Unmute this account"
                    } else {
                        "Mute this account"
                    };
                    if ui.button(mute_label).clicked() {
                        let current = self.account;
                        self.accounts[current].muted = !self.accounts[current].muted;
                        self.persist();
                    }
                })
                .map(|response| response.response.rect);
            if close_requested {
                open = false;
            }
            // A click anywhere else dismisses the menu, except on the frame it opened.
            if open && !self.menu_opened_this_frame {
                let clicked_elsewhere = ctx.input(|i| {
                    i.pointer.primary_clicked()
                        && i.pointer
                            .interact_pos()
                            .is_none_or(|pos| menu_rect.is_none_or(|rect| !rect.contains(pos)))
                });
                if clicked_elsewhere {
                    open = false;
                }
            }
            self.account_menu = open;
        }
        if self.new_chat_open {
            let mut open = self.new_chat_open;
            Window::new("New chat / account")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .title_bar(true)
                .default_size([420.0, 500.0])
                .show(ctx, |ui| {
                    if ui.button("Add another account").clicked() {
                        self.new_chat_open = false;
                        self.open_account_settings(ctx, true);
                    }
                    ui.separator();
                    let ai = self.account;
                    match self.accounts[ai].kind {
                        AccountKind::WhatsApp => {
                            let (status, paired) = self
                                .wa_accounts
                                .get(ai)
                                .and_then(|w| w.as_ref())
                                .map(|w| (w.status.clone(), w.paired))
                                .unwrap_or_else(|| ("WhatsApp not available".to_owned(), false));
                            ui.label(format!("WhatsApp: {status}"));
                            if !paired {
                                ui.label("Let the phone confirm this device in the main window first.");
                                ui.small("A new or unlinked account needs a QR scan before its chats appear.");
                                return;
                            }
                            ui.separator();
                            ui.label("Start a conversation by phone number");
                            ui.horizontal(|ui| {
                                ui.add(
                                    TextEdit::singleline(&mut self.start_chat_input)
                                        .hint_text("Country code and number")
                                        .desired_width(220.0),
                                );
                                if ui.button("Open").clicked() {
                                    let digits: String = self
                                        .start_chat_input
                                        .chars()
                                        .filter(|c| c.is_ascii_digit())
                                        .collect();
                                    if digits.len() >= 7 {
                                        self.open_wa_chat(ai, &format!("{digits}@s.whatsapp.net"));
                                        self.new_chat_open = false;
                                        self.notify("Chat opened — messages go through WhatsApp".to_owned(), ctx);
                                    } else {
                                        self.notify("Enter a phone number with its country code".to_owned(), ctx);
                                    }
                                }
                            });
                            ui.separator();
                            ui.label("Conversations");
                            ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                                if self.accounts[ai].chats.is_empty() {
                                    ui.label("Your real chats appear here after linking.");
                                }
                                for ci in 0..self.accounts[ai].chats.len() {
                                    let name = self.accounts[ai].chats[ci].name.clone();
                                    if ui.button(&name).clicked() {
                                        self.chat = name;
                                        self.new_chat_open = false;
                                    }
                                }
                            });
                        }
                        kind => {
                            ui.label(format!(
                                "{} accounts open in their own app or web window.",
                                kind.label()
                            ));
                            let url = self.accounts[ai].service_id.clone();
                            ui.small(&url);
                            let open_label = format!("Open {}", kind.label());
                            if ui.button(open_label).clicked() {
                                self.open_external_window(ai, ctx);
                                self.new_chat_open = false;
                            }
                        }
                    }
                });
            self.new_chat_open = open;
        }
        if self.attach_open {
            let mut open = self.attach_open;
            Window::new("Attach")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .anchor(Align2::LEFT_BOTTOM, Vec2::new(90.0, -110.0))
                .title_bar(false)
                .fixed_size([230.0, 92.0])
                .show(ctx, |ui| {
                    ui.label("Attachments are not supported in this build.");
                    ui.label("Text messages go through your linked WhatsApp account.");
                });
            self.attach_open = open;
        }
        if self.chat_menu_open {
            let mut open = self.chat_menu_open;
            let mut unread = false;
            let mut star = false;
            let mut save = false;
            let mut copy = false;
            let mut clear = false;
            Window::new("Chat actions")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .title_bar(false)
                .anchor(Align2::RIGHT_TOP, Vec2::new(-14.0, 110.0))
                .fixed_size([220.0, 264.0])
                .show(ctx, |ui| {
                    let name = self
                        .chat()
                        .map(|c| one_line(&c.name))
                        .unwrap_or_else(|| "This chat".to_owned());
                    let mut close_clicked = false;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(name).strong());
                        if ui.small_button("Close").clicked() {
                            close_clicked = true;
                        }
                    });
                    if close_clicked {
                        self.chat_menu_open = false;
                    }
                    ui.small("Actions for this conversation");
                    ui.add_space(6.0);
                    if ui.button("Mark as unread").clicked() {
                        unread = true;
                        self.chat_menu_open = false;
                    }
                    let star_label = if self.chat().is_some_and(|c| c.favorite) {
                        "Remove star"
                    } else {
                        "Star this chat"
                    };
                    if ui.button(star_label).clicked() {
                        star = true;
                        self.chat_menu_open = false;
                    }
                    if ui.button("Save chat to a text file").clicked() {
                        save = true;
                        self.chat_menu_open = false;
                    }
                    if ui.button("Copy history").clicked() {
                        copy = true;
                        self.chat_menu_open = false;
                    }
                    if ui.button("Clear chat").clicked() {
                        clear = true;
                        self.chat_menu_open = false;
                    }
                });
            if unread {
                if let Some(c) = self.chat_mut() {
                    c.unread = 1;
                }
                self.persist();
            }
            if star {
                if let Some(c) = self.chat_mut() {
                    c.favorite = !c.favorite;
                }
                self.persist();
                self.notify(
                    "Chat star updated — see the Favorites filter".to_owned(),
                    ctx,
                );
            }
            if save {
                self.save_chat(ctx, false);
            }
            if copy {
                if let Some(c) = self.chat() {
                    let text = chat_transcript(&c.name, &c.messages);
                    ctx.copy_text(text);
                    self.notify("Chat history copied".to_owned(), ctx);
                }
            }
            if clear {
                if let Some(c) = self.chat_mut() {
                    c.messages.clear();
                }
                self.persist();
            }
            self.chat_menu_open = open;
        }
    }

    fn draw_external_screen(&mut self, ui: &mut Ui, rect: Rect, p: Palette) {
        ui.painter().rect_filled(rect, 0.0, p.chat);
        let ai = self.account;
        let kind = self.accounts[ai].kind;
        let service = kind.label();
        let url = one_line(&self.accounts[ai].service_id);
        let center = rect.center();
        let initials = self.accounts[ai].initials.clone();
        let avatar = self.accounts[ai].avatar;
        chip_avatar(
            ui.painter(),
            center + Vec2::new(0.0, -96.0),
            30.0,
            avatar,
            p.accent,
            &initials,
            self.font_scale,
        );
        ui.painter().text(
            center + Vec2::new(0.0, -46.0),
            Align2::CENTER_CENTER,
            service,
            FontId::proportional(26.0 * self.font_scale),
            p.accent,
        );
        ui.painter().text(
            center + Vec2::new(0.0, -12.0),
            Align2::CENTER_CENTER,
            &self.accounts[ai].name,
            FontId::proportional(16.0 * self.font_scale),
            p.text,
        );
        ui.painter().text(
            center + Vec2::new(0.0, 20.0),
            Align2::CENTER_CENTER,
            "Messages stay in this service's own window.",
            FontId::proportional(13.0 * self.font_scale),
            p.secondary,
        );
        ui.painter().text(
            center + Vec2::new(0.0, 44.0),
            Align2::CENTER_CENTER,
            &url,
            FontId::proportional(11.0 * self.font_scale),
            p.dim,
        );
        let button_label = format!("Open {}", service);
        let button_w = (button_label.chars().count() as f32 * 8.0 + 64.0).max(220.0);
        let btn = Rect::from_center_size(center + Vec2::new(0.0, 94.0), Vec2::new(button_w, 44.0));
        let resp = ui.interact(
            btn,
            ui.scope_id().with(("open_service", ai)),
            Sense::click(),
        );
        let fill = if resp.hovered() {
            p.accent_soft
        } else {
            p.surface_hover
        };
        ui.painter().rect_filled(btn, CornerRadius::same(12), fill);
        ui.painter().text(
            btn.center(),
            Align2::CENTER_CENTER,
            &button_label,
            FontId::proportional(14.0 * self.font_scale),
            p.text,
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            self.open_external_window(ai, ui.ctx());
        }
        let hint = Rect::from_center_size(center + Vec2::new(0.0, 140.0), Vec2::new(400.0, 24.0));
        ui.painter().text(
            hint.center(),
            Align2::CENTER_CENTER,
            "Add more services from Accounts settings.",
            FontId::proportional(11.0 * self.font_scale),
            p.dim,
        );
    }

    fn open_external_window(&mut self, ai: usize, ctx: &Context) {
        let url = self.accounts[ai].service_id.clone();
        let name = self.accounts[ai].name.clone();
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("open").arg(&url).spawn();
        #[cfg(target_os = "windows")]
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", &url])
            .spawn();
        #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
        let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
        self.notify(format!("Opened {name}"), ctx);
    }

    fn add_service_account(&mut self, kind: AccountKind, url: &str, ctx: &Context) {
        let idx = self.accounts.len();
        let mut acc = external_account(kind, idx, url);
        let typed = one_line(self.new_account_name.trim()).to_owned();
        if !typed.is_empty() {
            acc.name = typed;
            acc.initials = initials_for(&acc.name);
        }
        self.accounts.push(acc);
        self.wa_accounts.push(None);
        self.account = idx;
        self.session_active = true;
        self.chat.clear();
        self.new_account_name.clear();
        self.new_service_kind = kind;
        self.persist();
        self.settings_open = false;
        self.notify(format!("{} account added", kind.label()), ctx);
    }

    fn draw_settings(&mut self, ctx: &Context) {
        let p = self.p();
        let mut open = self.settings_open;
        let mut close_clicked = false;
        Window::new("Settings")
            .open(&mut open)
            .default_size([760.0, 560.0])
            .min_size([560.0, 440.0])
            .resizable(true)
            .vscroll(true)
            .frame(
                Frame::new()
                    .fill(p.panel)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::ZERO)
                    .shadow(ctx.style_of(ctx.theme()).visuals.window_shadow),
            )
            .show(ctx, |ui| {
                let pages = [
                    SettingsPage::Appearance,
                    SettingsPage::Accounts,
                    SettingsPage::Chats,
                    SettingsPage::Privacy,
                    SettingsPage::Notifications,
                    SettingsPage::Advanced,
                ];
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(196.0, ui.available_height()),
                        Layout::top_down(Align::Min),
                        |ui| {
                            let nav = ui.available_rect_before_wrap();
                            ui.painter().rect_filled(nav, 0.0, p.surface);
                            let (head, _) =
                                ui.allocate_exact_size(Vec2::new(180.0, 56.0), Sense::hover());
                            icon_settings(
                                ui.painter(),
                                head.left_center() + Vec2::new(20.0, 0.0),
                                p.accent,
                                1.0,
                            );
                            ui.painter().text(
                                head.left_center() + Vec2::new(40.0, -10.0),
                                Align2::LEFT_CENTER,
                                "SETTINGS",
                                FontId::proportional(11.0 * self.font_scale),
                                p.accent,
                            );
                            ui.painter().text(
                                head.left_center() + Vec2::new(40.0, 8.0),
                                Align2::LEFT_CENTER,
                                "Carbon controls",
                                FontId::proportional(11.0 * self.font_scale),
                                p.secondary,
                            );
                            draw_rule(
                                ui.painter(),
                                Pos2::new(nav.min.x + 10.0, head.max.y),
                                Pos2::new(nav.max.x - 10.0, head.max.y),
                                p,
                            );
                            ui.add_space(10.0);
                            for page in pages {
                                let (r, resp) =
                                    ui.allocate_exact_size(Vec2::new(180.0, 46.0), Sense::click());
                                let row = r.shrink(3.0);
                                let selected = self.settings_page == page;
                                let fill = if selected {
                                    p.accent_soft
                                } else if resp.hovered() {
                                    p.surface_hover
                                } else {
                                    Color32::TRANSPARENT
                                };
                                ui.painter()
                                    .rect_filled(row, CornerRadius::same(10), fill);
                                if selected {
                                    ui.painter().rect_filled(
                                        Rect::from_min_max(
                                            row.min,
                                            Pos2::new(row.min.x + 3.0, row.max.y),
                                        ),
                                        CornerRadius::same(2),
                                        p.accent,
                                    );
                                }
                                settings_page_icon(
                                    ui.painter(),
                                    row.left_center() + Vec2::new(25.0, 0.0),
                                    page,
                                    if selected { p.accent } else { p.secondary },
                                );
                                ui.painter().text(
                                    row.left_center() + Vec2::new(47.0, 0.0),
                                    Align2::LEFT_CENTER,
                                    page.label(),
                                    FontId::proportional(13.5 * self.font_scale),
                                    if selected { p.accent } else { p.text },
                                );
                                if resp.clicked() {
                                    self.settings_page = page;
                                }
                            }
                            ui.add_space(8.0);
                            draw_rule(
                                ui.painter(),
                                Pos2::new(nav.min.x + 10.0, ui.cursor().min.y),
                                Pos2::new(nav.max.x - 10.0, ui.cursor().min.y),
                                p,
                            );
                            ui.add_space(6.0);
                            ui.small("Changes save as you go");
                        },
                    );
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.add_space(10.0);
                        let (head, _) =
                            ui.allocate_exact_size(Vec2::new(ui.available_width(), 58.0), Sense::hover());
                        ui.painter()
                            .rect_filled(head, CornerRadius::same(12), p.surface_hover);
                        icon_settings(
                            ui.painter(),
                            head.left_center() + Vec2::new(26.0, 0.0),
                            p.accent,
                            0.95,
                        );
                        ui.painter().text(
                            head.left_center() + Vec2::new(48.0, -10.0),
                            Align2::LEFT_CENTER,
                            self.settings_page.label(),
                            FontId::proportional(17.0 * self.font_scale),
                            p.text,
                        );
                        ui.painter().text(
                            head.left_center() + Vec2::new(48.0, 10.0),
                            Align2::LEFT_CENTER,
                            self.settings_page.description(),
                            FontId::proportional(11.0 * self.font_scale),
                            p.secondary,
                        );
                        let done = Rect::from_center_size(
                            Pos2::new(head.max.x - 42.0, head.center().y),
                            Vec2::new(60.0, 28.0),
                        );
                        ui.painter().rect_filled(done, CornerRadius::same(8), p.surface);
                        ui.painter().text(
                            done.center(),
                            Align2::CENTER_CENTER,
                            "Done",
                            FontId::proportional(12.0 * self.font_scale),
                            p.accent,
                        );
                        let done_resp =
                            ui.interact(done, ui.scope_id().with("settings_done"), Sense::click());
                        if done_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if done_resp.clicked() {
                            self.persist();
                            self.settings_open = false;
                            close_clicked = true;
                        }
                        ui.add_space(10.0);
                        Frame::new()
                            .fill(p.surface)
                            .stroke(Stroke::new(1.0, p.border))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::same(14))
                            .show(ui, |ui| {
                                match self.settings_page {
                            SettingsPage::Appearance => {
                                ui.label("AMOLED black keeps the window at true black.");
                                for choice in [
                                    ThemeChoice::Amoled,
                                    ThemeChoice::Dark,
                                    ThemeChoice::Darker,
                                    ThemeChoice::Slate,
                                    ThemeChoice::Light,
                                ] {
                                    let mut selected = self.theme == choice;
                                    if ui.radio_value(&mut selected, true, choice.label()).clicked() {
                                        self.theme = choice;
                                        self.applied_theme = None;
                                    }
                                }
                                ui.add_space(10.0);
                                if ui.checkbox(&mut self.cozy, "Cozy spacing and soft buttons").clicked() {
                                    self.applied_theme = None;
                                }
                                ui.checkbox(&mut self.wallpaper, "Faint doodles behind chat messages");
                                let before = self.font_scale;
                                ui.add(
                                    egui::Slider::new(&mut self.font_scale, 0.9..=1.4).text("Text size"),
                                );
                                if (before - self.font_scale).abs() > f32::EPSILON {
                                    self.applied_theme = None;
                                }
                            }
                            SettingsPage::Accounts => {
                                ui.label("Accounts");
                                ui.small("Add WhatsApp, Signal, Telegram, Instagram, Messenger or Teams accounts, then rename, colour, mute, reorder or set a quick pick.");
                                ui.small("Confirmed WhatsApp accounts reopen their saved chats. Only new or unlinked accounts scan a QR code.");
                                ui.add_space(8.0);

                                let swatches: [(Color32, &str); 6] = [
                                    (Color32::from_rgb(0x0d, 0x8a, 0x72), "Teal"),
                                    (Color32::from_rgb(0x46, 0x6e, 0xb8), "Blue"),
                                    (Color32::from_rgb(0x65, 0x4d, 0xf4), "Violet"),
                                    (Color32::from_rgb(0xc1, 0x86, 0x2c), "Amber"),
                                    (Color32::from_rgb(0xc4, 0x53, 0x6a), "Rose"),
                                    (Color32::from_rgb(0x68, 0x7a, 0x8c), "Slate"),
                                ];
                                let count = self.accounts.len();
                                let mut remove_idx: Option<usize> = None;
                                let mut select_idx: Option<usize> = None;
                                let mut rename_idx: Option<usize> = None;
                                let mut mute_idx: Option<usize> = None;
                                let mut default_idx: Option<usize> = None;
                                let mut move_idx: Option<(usize, bool)> = None;
                                for i in 0..count {
                                    let kind = self.accounts[i].kind;
                                    let name = one_line(&self.accounts[i].name);
                                    let service = self.accounts[i].service_id.clone();
                                    let chats = self.accounts[i].chats.len();
                                    let selected = i == self.account;
                                    let muted = self.accounts[i].muted;
                                    let is_default = self.accounts[i].is_default;
                                    let accent = self.p().accent;
                                    let mut chosen_color: Option<Color32> = None;
                                    let mut unlink = false;
                                    ui.group(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(kind.label()).strong());
                                            if selected { ui.label(RichText::new("active").color(accent)); }
                                            if is_default { ui.label(RichText::new("quick pick").color(accent)); }
                                            if muted { ui.small("muted"); }
                                        });
                                        ui.label(&name);
                                        ui.small(format!("ID: {service}"));
                                        if kind == AccountKind::WhatsApp {
                                            let status = self.wa_accounts.get(i).and_then(|w| w.as_ref()).map(|w| w.status.clone()).unwrap_or_else(|| "Unavailable".to_owned());
                                            ui.small(format!("Status: {}", one_line(&status)));
                                            ui.small(format!("Conversations: {chats}"));
                                        } else {
                                            ui.small(format!("Opens: {service}"));
                                        }
                                        ui.horizontal(|ui| {
                                            if ui.button(if selected { "Selected" } else { "Select" }).clicked() {
                                                select_idx = Some(i);
                                            }
                                            if ui.small_button("Rename").clicked() { rename_idx = Some(i); }
                                            if ui.small_button(if muted { "Unmute" } else { "Mute" }).clicked() { mute_idx = Some(i); }
                                            if !is_default && ui.small_button("Set quick pick").clicked() { default_idx = Some(i); }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.small("Colour");
                                            for (col, label) in swatches {
                                                if ui.button(RichText::new("●").color(col).size(15.0)).on_hover_text(label).clicked() {
                                                    chosen_color = Some(col);
                                                }
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            if i > 0 && ui.small_button("Move up").clicked() { move_idx = Some((i, true)); }
                                            if i + 1 < count && ui.small_button("Move down").clicked() { move_idx = Some((i, false)); }
                                            if kind == AccountKind::WhatsApp {
                                                let paired = self.wa_accounts.get(i).and_then(|w| w.as_ref()).is_some_and(|w| w.paired);
                                                if paired && ui.small_button("Unlink").clicked() { unlink = true; }
                                            } else {
                                                let open_label = format!("Open {}", kind.label());
                                                if ui.small_button(open_label).clicked() {
                                                    self.open_external_window(i, ctx);
                                                }
                                            }
                                            if count > 1 && ui.small_button("Remove account").clicked() { remove_idx = Some(i); }
                                        });
                                    });
                                    if let Some(col) = chosen_color {
                                        self.accounts[i].avatar = col;
                                        self.persist();
                                    }
                                    if unlink {
                                        if let Some(wa) = self.wa_accounts.get_mut(i).and_then(|w| w.as_mut()) {
                                            wa.wa.relink();
                                            wa.paired = false; wa.saved_link = false; clear_qr(wa);
                                            wa.status = "Preparing a fresh link code…".to_owned();
                                        }
                                        self.accounts[i].chats.clear();
                                        self.accounts[i].logged_in = false;
                                        self.persist();
                                    }
                                    ui.add_space(6.0);
                                }
                                if let Some(i) = select_idx {
                                    self.activate_account(i);
                                }
                                if let Some(i) = rename_idx {
                                    self.rename_account = Some(i);
                                    self.rename_input = self.accounts[i].name.clone();
                                }
                                if let Some(i) = mute_idx {
                                    self.accounts[i].muted = !self.accounts[i].muted;
                                    self.persist();
                                }
                                if let Some(i) = default_idx {
                                    for a in &mut self.accounts { a.is_default = false; }
                                    self.accounts[i].is_default = true;
                                    self.persist();
                                }
                                if let Some((i, up)) = move_idx {
                                    let j = if up { i - 1 } else { i + 1 };
                                    self.accounts.swap(i, j);
                                    if i < self.wa_accounts.len() && j < self.wa_accounts.len() {
                                        self.wa_accounts.swap(i, j);
                                    }
                                    if self.account == i { self.account = j; }
                                    else if self.account == j { self.account = i; }
                                    if self.adding_whatsapp == Some(i) { self.adding_whatsapp = Some(j); }
                                    else if self.adding_whatsapp == Some(j) { self.adding_whatsapp = Some(i); }
                                    self.chat = first_chat_name(&self.accounts, self.account).unwrap_or_default();
                                    self.persist();
                                }
                                if let Some(i) = remove_idx {
                                    if let Some(wa) = self.wa_accounts.get(i).and_then(|w| w.as_ref()) {
                                        wa.wa.forget();
                                    }
                                    self.accounts.remove(i);
                                    if i < self.wa_accounts.len() { self.wa_accounts.remove(i); }
                                    if self.rename_account == Some(i) { self.rename_account = None; }
                                    if self.adding_whatsapp == Some(i) { self.adding_whatsapp = None; }
                                    if self.account >= self.accounts.len() { self.account = self.accounts.len().saturating_sub(1); }
                                    self.chat = first_chat_name(&self.accounts, self.account).unwrap_or_default();
                                    self.persist();
                                }
                                if let Some(i) = self.rename_account {
                                    if i < self.accounts.len() {
                                        ui.separator();
                                        ui.label("Rename account");
                                        let mut value = self.rename_input.clone();
                                        let mut save_name: Option<String> = None;
                                        let mut cancel = false;
                                        ui.horizontal(|ui| {
                                            ui.text_edit_singleline(&mut value);
                                            if ui.button("Save name").clicked() {
                                                save_name = Some(one_line(value.trim()).to_owned());
                                            }
                                            if ui.button("Cancel").clicked() { cancel = true; }
                                        });
                                        self.rename_input = value;
                                        if cancel {
                                            self.rename_account = None;
                                        } else if let Some(name) = save_name {
                                            if !name.is_empty() {
                                                self.accounts[i].name = name.clone();
                                                self.accounts[i].initials = initials_for(&name);
                                            }
                                            self.rename_account = None;
                                            self.persist();
                                        }
                                    }
                                }

                                ui.separator();
                                ui.label("Add WhatsApp account");
                                ui.small("A new account gets its own QR code and keeps its chats separate.");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        TextEdit::singleline(&mut self.new_account_name)
                                            .id(egui::Id::unique("new_account_name"))
                                            .hint_text("Account name")
                                            .desired_width(180.0),
                                    );
                                    if ui.button("Add WhatsApp").clicked() {
                                        let name = self.new_account_name.clone();
                                        self.add_whatsapp_account(&name, ctx);
                                    }
                                });

                                ui.add_space(10.0);
                                ui.label("Add another messaging service");
                                ui.small("Each service gets its own account in the switcher. Chats stay inside that service's own app or web window.");
                                let mut quick_add: Option<AccountKind> = None;
                                ui.horizontal_wrapped(|ui| {
                                    for kind in AccountKind::EXTERNAL {
                                        let label = format!("+ {}", kind.label());
                                        if ui.button(label).clicked() {
                                            quick_add = Some(kind);
                                        }
                                    }
                                });
                                ui.add_space(6.0);
                                ui.label("Or use your own link");
                                let mut custom_add: Option<(AccountKind, String)> = None;
                                let mut bad_url = false;
                                ui.horizontal(|ui| {
                                    egui::ComboBox::from_id_salt("service_kind")
                                        .selected_text(self.new_service_kind.label())
                                        .show_ui(ui, |ui| {
                                            for kind in AccountKind::EXTERNAL {
                                                ui.selectable_value(&mut self.new_service_kind, kind, kind.label());
                                            }
                                        });
                                    ui.add(
                                        TextEdit::singleline(&mut self.new_service_url)
                                            .hint_text("https://...")
                                            .desired_width(240.0),
                                    );
                                    if ui.button("Add service").clicked() {
                                        let url = self.new_service_url.trim().to_owned();
                                        if url.starts_with("http://") || url.starts_with("https://") {
                                            custom_add = Some((self.new_service_kind, url));
                                        } else {
                                            bad_url = true;
                                        }
                                    }
                                });
                                if let Some(kind) = quick_add {
                                    let url = kind.default_url().to_owned();
                                    self.add_service_account(kind, &url, ctx);
                                }
                                if let Some((kind, url)) = custom_add {
                                    self.add_service_account(kind, &url, ctx);
                                    self.new_service_url.clear();
                                }
                                if bad_url {
                                    self.notify("Enter a link starting with http:// or https://".to_owned(), ctx);
                                }
                            }
                            SettingsPage::Chats => {
                                ui.checkbox(&mut self.enter_sends, "Enter sends a message");
                                ui.checkbox(&mut self.hide_previews, "Hide message previews");
                                ui.label("Click a message to reply, react, copy, forward or delete it.");
                                ui.separator();
                                ui.label("Your outgoing messages show: clock = sending, one check = sent, two grey checks = delivered, two blue checks = read, red ! = not sent.");
                                ui.small("Select a sent message to see its status in words.");
                            }
                            SettingsPage::Privacy => {
                                ui.checkbox(&mut self.app_lock, "Lock the window");
                                if self.app_lock && ui.button("Lock now").clicked() {
                                    self.locked = true;
                                }
                                ui.label("Unlock code: 1234");
                                ui.separator();
                                ui.label("Accounts that were linked before reopen with their saved chats.");
                                ui.small("Only a new or unlinked account needs a QR scan. Unlink an account in Accounts to start fresh.");
                            }
                            SettingsPage::Notifications => {
                                ui.checkbox(&mut self.notifications, "Show in-app notifications");
                                ui.checkbox(&mut self.sound, "Play a short sound for incoming messages");
                                ui.label("Desktop system notifications need an OS integration.");
                            }
                            SettingsPage::Advanced => {
                                ui.label("This is a native WhatsApp companion: it talks to your phone through the WhatsApp Web protocol, with no browser engine.");
                                ui.label("Text messages are supported. Media, calls and reactions are not implemented in this build.");
                                ui.horizontal(|ui| {
                                    if ui.button("Copy all chat histories").clicked() {
                                        ctx.copy_text(self.all_chat_transcripts());
                                    }
                                    if ui.button("Save all to text files").clicked() {
                                        self.save_chat(ctx, true);
                                    }
                                });
                                ui.separator();
                                ui.label("Keyboard shortcuts");
                                ui.small("Ctrl+K — focus chat search (Command on a Mac)");
                                ui.small("Ctrl+F — find in this chat, or search chats before linking");
                                ui.small("Ctrl+N — start a new chat");
                                ui.small("Ctrl+S — open or close Settings");
                                ui.small("Enter — send or save an edit; Shift+Enter — new line (or Ctrl+Enter when Enter sends is off)");
                                ui.small("Escape — close a window, picker or search bar");
                            }
                        }
                            });
                    });
                });
            });
        if close_clicked {
            open = false;
        }
        // Settings apply immediately and are remembered on close, like ZapFast.
        if self.settings_open && !open {
            self.persist();
        }
        self.settings_open = open;
    }

    fn draw_lock(&mut self, ui: &mut Ui) {
        let p = self.p();
        {
            let r = ui.available_rect_before_wrap();
            ui.painter().rect_filled(r, 0.0, p.window);
            let card = Rect::from_center_size(r.center(), Vec2::new(340.0, 220.0));
            ui.painter()
                .rect_filled(card, CornerRadius::same(16), p.panel);
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(card.shrink(28.0))
                    .layout(Layout::top_down(Align::Center)),
            );
            child.add_space(8.0);
            child.label(RichText::new("Locked").heading().color(p.text));
            child.add_space(10.0);
            let edit = TextEdit::singleline(&mut self.passcode)
                .password(true)
                .hint_text("4-digit code")
                .desired_width(220.0);
            child.add(edit);
            if child.button("Unlock").clicked() {
                if self.passcode == "1234" {
                    self.locked = false;
                    self.passcode.clear();
                } else {
                    self.passcode.clear();
                }
            }
        }
    }

    fn draw_toast(&mut self, ctx: &Context, p: Palette) {
        let Some((text, at)) = self.toast.clone() else {
            return;
        };
        let now = ctx.input(|i| i.time);
        if now - at > 2.6 {
            self.toast = None;
            return;
        }
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(Align2::RIGHT_TOP, Vec2::new(-20.0, 104.0))
            .show(ctx, |ui| {
                Frame::new()
                    .fill(p.surface_hover)
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(18, 12))
                    .show(ui, |ui| {
                        ui.label(RichText::new(text).color(p.text).size(12.0));
                    });
            });
    }
}

/// A one-pixel border between panels, drawn the same way everywhere.
fn draw_rule(p: &egui::Painter, from: Pos2, to: Pos2, palette: Palette) {
    p.line_segment([from, to], Stroke::new(1.0, palette.border));
}

/// Drop a stale QR image whenever a link state changes.
fn clear_qr(wa: &mut WaAccount) {
    wa.qr = None;
    wa.qr_texture = None;
}

/// The first conversation title of an account, when it has any chats.
fn first_chat_name(accounts: &[Account], account: usize) -> Option<String> {
    accounts
        .get(account)
        .and_then(|a| a.chats.first())
        .map(|c| c.name.clone())
}

/// Emoji search words, shared by the empty-state hint and the picker rows.
fn emoji_matches(name: &str, words: &str, query: &str) -> bool {
    query.is_empty() || format!("{name} {words}").contains(query)
}

/// Horizontal room beside the timestamp for an outgoing message's status.
fn status_width(delivery: Delivery, scale: f32) -> f32 {
    match delivery {
        Delivery::Pending => 21.0 * scale,
        Delivery::Sent => 17.0 * scale,
        Delivery::Delivered | Delivery::Read => 29.0 * scale,
        Delivery::Failed => 17.0 * scale,
    }
}

fn draw_check(painter: &egui::Painter, center: Pos2, offset: f32, color: Color32, scale: f32) {
    // Drawn rather than typed so the marks stay clear at every font scale.
    let stroke = Stroke::new(2.0 * scale, color);
    painter.line_segment(
        [
            center + Vec2::new(offset - 5.2 * scale, 0.4 * scale),
            center + Vec2::new(offset - 1.4 * scale, 4.0 * scale),
        ],
        stroke,
    );
    painter.line_segment(
        [
            center + Vec2::new(offset - 1.4 * scale, 4.0 * scale),
            center + Vec2::new(offset + 5.4 * scale, -4.2 * scale),
        ],
        stroke,
    );
}

/// Small, font-independent status marks: waiting, sent, delivered, read or failed.
fn draw_status_mark(
    painter: &egui::Painter,
    center: Pos2,
    delivery: Delivery,
    scale: f32,
    p: Palette,
) {
    let color = match delivery {
        Delivery::Read => p.link,
        Delivery::Failed => p.danger,
        _ => p.dim,
    };
    match delivery {
        Delivery::Pending => {
            painter.circle_stroke(center, 6.0 * scale, Stroke::new(1.6 * scale, color));
            let stroke = Stroke::new(1.6 * scale, color);
            painter.line_segment([center, center + Vec2::new(0.0, -3.6 * scale)], stroke);
            painter.line_segment(
                [center, center + Vec2::new(3.2 * scale, 1.6 * scale)],
                stroke,
            );
        }
        Delivery::Sent => draw_check(painter, center, 0.0, color, scale),
        Delivery::Delivered | Delivery::Read => {
            // Two separate checks, not one wider glyph, so "received" is
            // unmistakable; read uses the same pair in blue.
            draw_check(painter, center, -4.2 * scale, color, scale);
            draw_check(painter, center, 4.2 * scale, color, scale);
        }
        Delivery::Failed => {
            painter.circle_stroke(center, 6.5 * scale, Stroke::new(1.6 * scale, color));
            painter.text(
                center,
                Align2::CENTER_CENTER,
                "!",
                FontId::proportional(9.0 * scale),
                color,
            );
        }
    }
}

struct Detail {
    body: String,
    extra_height: f32,
    top_offset: f32,
}

/// Only messages we sent can be changed on the phone; other rows can just be
/// hidden from this window without touching the linked account.
fn message_action_labels(outgoing: bool) -> Vec<&'static str> {
    if outgoing {
        vec!["Reply", "React", "Copy", "Forward", "Edit", "Delete"]
    } else {
        vec!["Reply", "React", "Copy", "Forward", "Hide"]
    }
}

fn message_detail(msg: &Message) -> Detail {
    match &msg.kind {
        MessageKind::File { name, meta } => Detail {
            body: format!("{name}\n{meta}"),
            extra_height: 0.0,
            top_offset: 0.0,
        },
        MessageKind::Voice { seconds } => Detail {
            body: format!("Voice message (0:{:02})", seconds),
            extra_height: 4.0,
            top_offset: 6.0,
        },
        MessageKind::Image { caption } => Detail {
            body: caption.clone(),
            extra_height: 48.0,
            top_offset: 48.0,
        },
        MessageKind::Link { title, subtitle } => Detail {
            body: format!("{title}\n{subtitle}"),
            extra_height: 8.0,
            top_offset: 8.0,
        },
        MessageKind::Text => Detail {
            body: msg.text.clone(),
            extra_height: 0.0,
            top_offset: 0.0,
        },
    }
}

/// Play a short local chime for a new incoming message. The tone is generated
/// once into the app's data folder; no network or extra dependency is needed.
fn play_message_sound() {
    const SAMPLE_RATE: u32 = 22_050;
    const DURATION_MS: u32 = 140;
    let path = state::data_dir().join("message.wav");
    if !path.exists() {
        let samples = SAMPLE_RATE * DURATION_MS / 1000;
        let mut pcm = Vec::with_capacity(samples as usize * 2);
        for i in 0..samples {
            let seconds = i as f32 / SAMPLE_RATE as f32;
            let envelope = 1.0 - seconds / (DURATION_MS as f32 / 1000.0);
            let tone = (seconds * 2.0 * std::f32::consts::PI * 880.0).sin();
            let value = (tone * envelope * 0.22 * i16::MAX as f32) as i16;
            pcm.extend_from_slice(&value.to_le_bytes());
        }
        let data_len = pcm.len() as u32;
        let mut wav = Vec::with_capacity(44 + pcm.len());
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_len).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
        wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        wav.extend_from_slice(&pcm);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&path, wav);
    }

    #[cfg(target_os = "windows")]
    {
        let script = format!(
            "(New-Object Media.SoundPlayer '{}').PlaySync()",
            path.to_string_lossy().replace('\'', "''")
        );
        let mut command = Command::new("powershell");
        command.args(["-NoProfile", "-Command", &script]);
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let _ = command.spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("afplay").arg(&path).spawn();
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if Command::new("paplay").arg(&path).spawn().is_err() {
            let _ = Command::new("aplay").arg(&path).spawn();
        }
    }
}

fn chrono_like_time() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() % 86400)
        .unwrap_or(0);
    let hour = secs / 3600;
    let min = (secs % 3600) / 60;
    let suffix = if hour >= 12 { "PM" } else { "AM" };
    let h12 = match hour % 12 {
        0 => 12,
        h => h,
    };
    format!("{h12}:{min:02} {suffix}")
}

/// Width of one line of text in logical pixels.
fn text_width(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
            .rect
            .width()
    })
}

/// Faint chat wallpaper shapes, kept neutral so every theme stays readable.
fn draw_doodles(painter: &egui::Painter, rect: Rect, p: Palette) {
    let ink = p.dim.gamma_multiply(0.16);
    let cell = 78.0;
    let cols = (rect.width() / cell).ceil() as i32;
    let rows = (rect.height() / cell).ceil() as i32;
    for row in 0..rows {
        for col in 0..cols {
            let index = (row * 7 + col * 13).unsigned_abs() as usize;
            let center = rect.min
                + Vec2::new(
                    col as f32 * cell + cell * 0.5 + (row % 2) as f32 * cell * 0.5,
                    row as f32 * cell + cell * 0.6,
                );
            if !rect.contains(center) {
                continue;
            }
            match index % 5 {
                0 => {
                    painter.circle_stroke(center, 4.0, Stroke::new(1.2, ink));
                }
                1 => {
                    painter.line_segment(
                        [center - Vec2::new(4.0, 0.0), center + Vec2::new(4.0, 0.0)],
                        Stroke::new(1.2, ink),
                    );
                    painter.line_segment(
                        [center - Vec2::new(0.0, 4.0), center + Vec2::new(0.0, 4.0)],
                        Stroke::new(1.2, ink),
                    );
                }
                2 => {
                    let top = center - Vec2::new(0.0, 5.0);
                    let right = center + Vec2::new(5.0, 0.0);
                    let bottom = center + Vec2::new(0.0, 5.0);
                    let left = center - Vec2::new(5.0, 0.0);
                    painter.line_segment([top, right], Stroke::new(1.2, ink));
                    painter.line_segment([right, bottom], Stroke::new(1.2, ink));
                    painter.line_segment([bottom, left], Stroke::new(1.2, ink));
                    painter.line_segment([left, top], Stroke::new(1.2, ink));
                }
                3 => {
                    painter.circle_filled(center, 1.8, ink);
                }
                _ => {
                    painter.line_segment(
                        [center - Vec2::new(3.0, 3.0), center + Vec2::new(3.0, 3.0)],
                        Stroke::new(1.2, ink),
                    );
                    painter.line_segment(
                        [center - Vec2::new(3.0, -3.0), center + Vec2::new(3.0, -3.0)],
                        Stroke::new(1.2, ink),
                    );
                }
            }
        }
    }
}

/// WhatsApp previews often contain several lines. A one-line row must show
/// them as one line, or painter.text draws every line on top of the next row.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Cut a label to the room it actually has. Long chat names and previews
/// must never run into a timestamp, badge or header icon.
fn clipped_text(ui: &Ui, text: &str, font: FontId, max_width: f32) -> String {
    let text = one_line(text);
    if text.is_empty() || max_width <= 10.0 {
        return String::new();
    }
    ui.fonts_mut(|fonts| {
        let full = fonts.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE);
        if full.rect.width() <= max_width {
            return text.to_owned();
        }
        let chars: Vec<char> = text.chars().collect();
        let mut low = 0usize;
        let mut high = chars.len();
        while low < high {
            let mid = (low + high).div_ceil(2);
            let candidate: String = chars[..mid].iter().collect();
            let width = fonts
                .layout_no_wrap(format!("{candidate}…"), font.clone(), Color32::WHITE)
                .rect
                .width();
            if width <= max_width {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        let prefix: String = chars[..low].iter().collect();
        format!("{prefix}…")
    })
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn chip_avatar(
    painter: &egui::Painter,
    center: Pos2,
    r: f32,
    fill: Color32,
    badge: Color32,
    initials: &str,
    scale: f32,
) {
    // A soft ring makes the avatar feel like a real account photo frame, not a
    // placeholder block. The fill is the account's own colour.
    painter.circle_filled(center, r, fill);
    painter.circle_stroke(
        center,
        r,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
    );
    let label = if initials.trim().is_empty() {
        "?"
    } else {
        initials
    };
    painter.text(
        center,
        Align2::CENTER_CENTER,
        label,
        FontId::proportional((r * 0.72).clamp(10.0, 15.0) * scale.min(1.1)),
        Color32::from_rgb(0xf8, 0xfb, 0xfc),
    );
    if badge != Color32::TRANSPARENT {
        let dot = center + Vec2::new(r * 0.72, r * 0.72);
        painter.circle_filled(dot, 4.4, Color32::from_rgb(0x0b, 0x14, 0x1a));
        painter.circle_filled(dot, 3.2, badge);
    }
}

fn icon_plus(painter: &egui::Painter, c: Pos2, color: Color32) {
    painter.line_segment(
        [c - Vec2::new(6.0, 0.0), c + Vec2::new(6.0, 0.0)],
        Stroke::new(1.5, color),
    );
    painter.line_segment(
        [c - Vec2::new(0.0, 6.0), c + Vec2::new(0.0, 6.0)],
        Stroke::new(1.5, color),
    );
}

fn icon_menu(painter: &egui::Painter, c: Pos2, color: Color32) {
    for dy in [-5.0, 0.0, 5.0] {
        painter.line_segment(
            [c - Vec2::new(6.0, dy), c + Vec2::new(6.0, dy)],
            Stroke::new(1.5, color),
        );
    }
}

/// A true cogwheel: eight teeth around a ring, with a hollow centre. This is
/// the Settings entry point, so it must not read as a generic three-dot menu.
fn icon_settings(painter: &egui::Painter, c: Pos2, color: Color32, scale: f32) {
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.0;
        let dir = Vec2::new(a.cos(), a.sin());
        let side = Vec2::new(-dir.y, dir.x);
        let inner = c + dir * (5.7 * scale);
        let outer = c + dir * (9.2 * scale);
        let half = 1.5 * scale;
        let tooth = vec![
            inner - side * half,
            outer - side * half,
            outer + side * half,
            inner + side * half,
        ];
        painter.add(Shape::convex_polygon(tooth, color, Stroke::NONE));
    }
    let stroke = Stroke::new(1.7 * scale, color);
    painter.circle_stroke(c, 6.2 * scale, stroke);
    painter.circle_stroke(c, 2.6 * scale, stroke);
}

/// Small pictograms for the Settings navigation, drawn from plain shapes so
/// each page can be recognised without relying on text alone.
fn settings_page_icon(painter: &egui::Painter, c: Pos2, page: SettingsPage, color: Color32) {
    let s = Stroke::new(1.4, color);
    match page {
        SettingsPage::Appearance => {
            painter.circle_stroke(c, 7.0, s);
            painter.circle_filled(c + Vec2::new(-2.8, -2.2), 1.5, color);
            painter.circle_filled(c + Vec2::new(2.8, -2.2), 1.5, color);
            painter.circle_filled(c + Vec2::new(0.0, 3.2), 1.5, color);
        }
        SettingsPage::Accounts => {
            painter.circle_stroke(c + Vec2::new(-3.6, -3.4), 2.4, s);
            painter.circle_stroke(c + Vec2::new(3.6, -3.4), 2.4, s);
            painter.line(
                vec![
                    c + Vec2::new(-8.0, 6.5),
                    c + Vec2::new(-7.0, 2.0),
                    c + Vec2::new(-3.6, 0.6),
                    c + Vec2::new(3.6, 0.6),
                    c + Vec2::new(7.0, 2.0),
                    c + Vec2::new(8.0, 6.5),
                ],
                s,
            );
        }
        SettingsPage::Chats => {
            painter.add(Shape::closed_line(
                vec![
                    c + Vec2::new(-7.5, -6.0),
                    c + Vec2::new(7.5, -6.0),
                    c + Vec2::new(7.5, 4.0),
                    c + Vec2::new(1.5, 4.0),
                    c + Vec2::new(-2.0, 8.0),
                    c + Vec2::new(-2.0, 4.0),
                    c + Vec2::new(-7.5, 4.0),
                ],
                s,
            ));
        }
        SettingsPage::Privacy => {
            painter.add(Shape::closed_line(
                vec![
                    c + Vec2::new(0.0, -8.0),
                    c + Vec2::new(7.0, -5.0),
                    c + Vec2::new(6.0, 2.0),
                    c + Vec2::new(0.0, 8.0),
                    c + Vec2::new(-6.0, 2.0),
                    c + Vec2::new(-7.0, -5.0),
                ],
                s,
            ));
            painter.circle_stroke(c + Vec2::new(0.0, -1.0), 2.0, s);
            painter.line_segment([c + Vec2::new(0.0, 1.0), c + Vec2::new(0.0, 4.0)], s);
        }
        SettingsPage::Notifications => {
            painter.line(
                vec![
                    c + Vec2::new(-6.0, 4.0),
                    c + Vec2::new(-5.0, -2.0),
                    c + Vec2::new(-2.5, -6.0),
                    c + Vec2::new(2.5, -6.0),
                    c + Vec2::new(5.0, -2.0),
                    c + Vec2::new(6.0, 4.0),
                ],
                s,
            );
            painter.line_segment([c + Vec2::new(-7.0, 4.5), c + Vec2::new(7.0, 4.5)], s);
            painter.circle_stroke(c + Vec2::new(0.0, 7.0), 1.6, s);
        }
        SettingsPage::Advanced => {
            for (dy, x) in [(-5.0, -2.0), (0.0, 3.0), (5.0, -3.0)] {
                painter.line_segment([c + Vec2::new(-8.0, dy), c + Vec2::new(8.0, dy)], s);
                painter.circle_filled(c + Vec2::new(x, dy), 2.2, color);
            }
        }
    }
}

fn icon_search(painter: &egui::Painter, c: Pos2, color: Color32, r: f32) {
    painter.circle_stroke(c, r, Stroke::new(1.4, color));
    painter.line_segment(
        [
            c + Vec2::new(r * 0.7, r * 0.7),
            c + Vec2::new(r * 1.5, r * 1.5),
        ],
        Stroke::new(1.5, color),
    );
}

impl eframe::App for ChatApp {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        ChatApp::logic(self, ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        ChatApp::ui(self, ui);
    }
}

fn main() -> eframe::Result<()> {
    let mut screenshot: Option<String> = None;
    let mut frames: usize = 120;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--screenshot" => {
                screenshot = args.next();
            }
            "--frames" => {
                if let Some(v) = args.next().and_then(|s| s.parse::<usize>().ok()) {
                    frames = v;
                }
            }
            _ => {}
        }
    }
    let shot_active = screenshot.is_some();
    if shot_active {
        // Wayland withholds redraw callbacks from an inactive window, so use
        // X11 for the hidden screenshot window. The window still stays unfocused.
        std::env::remove_var("WAYLAND_DISPLAY");
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Carbon")
            .with_inner_size([900.0, 680.0])
            .with_min_inner_size([640.0, 480.0])
            .with_active(!shot_active),
        ..Default::default()
    };
    if shot_active {
        #[cfg(target_os = "windows")]
        {
            options.viewport = options
                .viewport
                .with_window_level(egui::viewport::WindowLevel::AlwaysOnBottom);
        }
        #[cfg(target_os = "macos")]
        {
            options.event_loop_builder = Some(Box::new(|builder| {
                use winit::platform::macos::EventLoopBuilderExtMacOS;
                builder.with_activate_ignoring_other_apps(false);
            }));
        }
    }
    let shot = screenshot.map(|path| Shot {
        path,
        frames: 0,
        target: frames,
        requested: false,
    });
    eframe::run_native(
        "Carbon",
        options,
        Box::new(move |cc| Ok(Box::new(ChatApp::new(&cc.egui_ctx, shot.clone())))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returning_account_opens_saved_chats() {
        let mut account = data::empty_whatsapp_account(0);
        assert!(!ChatApp::opens_saved_chats(&account, true));
        account.logged_in = true;
        assert!(ChatApp::opens_saved_chats(&account, true));
        // A confirmed login without its store still needs a fresh scan.
        assert!(!ChatApp::opens_saved_chats(&account, false));
    }

    #[test]
    fn startup_prefers_a_returning_whatsapp_account() {
        let mut returning = data::empty_whatsapp_account(0);
        returning.logged_in = true;
        let mut quick_pick = data::empty_whatsapp_account(1);
        quick_pick.is_default = true;
        let accounts = vec![returning, quick_pick];
        assert_eq!(ChatApp::startup_account(&accounts, |i| i == 0), 0);
        // Without a confirmed link, the saved quick pick still opens WhatsApp.
        assert_eq!(ChatApp::startup_account(&accounts, |_| false), 1);
    }

    #[test]
    fn startup_opens_whatsapp_before_other_services() {
        let telegram =
            data::external_account(data::AccountKind::Telegram, 0, "https://example.invalid/");
        let whatsapp = data::empty_whatsapp_account(1);
        let accounts = vec![telegram, whatsapp];
        assert_eq!(ChatApp::startup_account(&accounts, |_| false), 1);
    }
}
