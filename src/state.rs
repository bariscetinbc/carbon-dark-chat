use crate::data::{
    avatar_for_seed, initials_for, Account, AccountKind, Chat, Delivery, Message, MessageKind,
};
use eframe::egui::Color32;
use std::fs;
use std::path::PathBuf;

pub struct SavedState {
    pub accounts: Vec<Account>,
    pub display_name: String,
}

/// Where this copy of the app keeps its settings. Chosen at runtime so a
/// downloaded build never writes into the folder it was compiled in.
pub fn data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/Application Support"));
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")));

    base.unwrap_or_else(|| PathBuf::from(".")).join("carbon")
}

fn file_path() -> PathBuf {
    data_dir().join("chat-history.txt")
}

fn esc(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn unesc(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn color(hex: &str) -> Color32 {
    let n = u32::from_str_radix(hex.trim_start_matches("0x"), 16).unwrap_or(0x2f_7d_8f);
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

fn hex(c: Color32) -> String {
    format!(
        "{:06x}",
        (u32::from(c.r()) << 16) | (u32::from(c.g()) << 8) | u32::from(c.b())
    )
}

fn flag(value: bool) -> &'static str {
    if value {
        "1"
    } else {
        "0"
    }
}

fn parse_flag(value: Option<&&str>) -> bool {
    value.is_some_and(|v| *v == "1")
}

pub fn serialize(accounts: &[Account], display_name: &str) -> String {
    let mut out = String::new();
    // The second header column and the fourth account column are kept for older
    // readers; this app no longer uses either value.
    out.push_str(&format!("S2\t{}\twhatsapp\n", esc(display_name)));
    for account in accounts {
        // A3 adds the confirmed-login flag. A2 lines are still read so an
        // older saved state keeps its chats and is treated as returning.
        out.push_str(&format!(
            "A3\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            account.kind.code(),
            esc(&account.name),
            esc(&account.initials),
            hex(account.avatar),
            0,
            esc(&account.service_id),
            flag(account.muted),
            flag(account.is_default),
            flag(account.logged_in),
        ));
        for (jid, name) in &account.contact_names {
            out.push_str(&format!("N\t{}\t{}\n", esc(jid), esc(name)));
        }
        for chat in &account.chats {
            out.push_str(&format!(
                "C\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                esc(&chat.name),
                esc(&chat.initials),
                hex(chat.avatar),
                esc(&chat.status),
                esc(&chat.time),
                esc(&chat.preview),
                chat.unread,
                flag(chat.favorite),
                flag(chat.private),
                flag(chat.online),
                flag(chat.group),
                esc(chat.peer_id.as_deref().unwrap_or(""))
            ));
            for msg in &chat.messages {
                let (kind, extra) = match &msg.kind {
                    MessageKind::Text => ("T", String::new()),
                    MessageKind::File { name, meta } => {
                        ("F", format!("\t{}\t{}", esc(name), esc(meta)))
                    }
                    MessageKind::Voice { seconds } => ("V", format!("\t{}", seconds)),
                    MessageKind::Image { caption } => ("I", format!("\t{}", esc(caption))),
                    MessageKind::Link { title, subtitle } => {
                        ("L", format!("\t{}\t{}", esc(title), esc(subtitle)))
                    }
                };
                // M4 adds the edited/revoked marks after the timestamp so an
                // edit or a delete for everyone survives a restart. Older M3,
                // M2 and M lines are still read with both marks cleared.
                out.push_str(&format!(
                    "M4\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                    flag(msg.outgoing),
                    esc(&msg.text),
                    esc(&msg.time),
                    msg.delivery.code(),
                    esc(msg.reaction.as_deref().unwrap_or("")),
                    esc(msg.reply.as_deref().unwrap_or("")),
                    esc(&msg.id),
                    kind,
                    extra,
                    msg.timestamp,
                    flag(msg.edited),
                    flag(msg.deleted)
                ));
            }
        }
    }
    out
}

pub fn save(accounts: &[Account], display_name: &str) {
    let out = serialize(accounts, display_name);
    let path = file_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, out);
}

pub fn parse(text: &str) -> Option<SavedState> {
    let mut lines = text.lines();
    let header = lines.next()?;
    let fields: Vec<&str> = header.split('\t').collect();
    if !(fields.first() == Some(&"S") || fields.first() == Some(&"S2")) || fields.len() < 3 {
        return None;
    }
    let display_name = unesc(fields[1]);
    let mut accounts: Vec<Account> = Vec::new();
    // Legacy account lines have no login flag. If they hold saved chats or
    // contact names, they came from a phone that was linked before.
    let mut legacy_login: Vec<bool> = Vec::new();

    for line in lines {
        if let Some(rest) = line.strip_prefix("A3\t") {
            let f: Vec<&str> = rest.split('\t').collect();
            if f.len() < 6 {
                continue;
            }
            let kind = AccountKind::from_code(f[0]);
            let name = unesc(f[1]);
            accounts.push(Account {
                kind,
                name: name.clone(),
                initials: unesc(f[2]),
                avatar: color(f[3]),
                chats: Vec::new(),
                service_id: unesc(f[5]),
                muted: parse_flag(f.get(6)),
                is_default: parse_flag(f.get(7)),
                logged_in: parse_flag(f.get(8)),
                contact_names: std::collections::BTreeMap::new(),
            });
            legacy_login.push(false);
        } else if let Some(rest) = line.strip_prefix("A2\t") {
            let f: Vec<&str> = rest.split('\t').collect();
            if f.len() < 6 {
                continue;
            }
            let kind = AccountKind::from_code(f[0]);
            let name = unesc(f[1]);
            accounts.push(Account {
                kind,
                name: name.clone(),
                initials: unesc(f[2]),
                avatar: color(f[3]),
                chats: Vec::new(),
                service_id: unesc(f[5]),
                muted: parse_flag(f.get(6)),
                is_default: parse_flag(f.get(7)),
                logged_in: false,
                contact_names: std::collections::BTreeMap::new(),
            });
            legacy_login.push(true);
        } else if let Some(rest) = line.strip_prefix("A\t") {
            let f: Vec<&str> = rest.split('\t').collect();
            if f.len() < 4 {
                continue;
            }
            let name = unesc(f[0]);
            accounts.push(Account {
                kind: AccountKind::WhatsApp,
                name: name.clone(),
                initials: unesc(f[1]),
                avatar: color(f[2]),
                chats: Vec::new(),
                service_id: format!("whatsapp-{}", accounts.len()),
                muted: false,
                // Opening an account is a deliberate choice, never an import side effect.
                is_default: false,
                logged_in: false,
                contact_names: std::collections::BTreeMap::new(),
            });
            legacy_login.push(true);
        } else if let Some(rest) = line.strip_prefix("N\t") {
            let f: Vec<&str> = rest.split('\t').collect();
            let (Some(jid), Some(name)) = (f.first(), f.get(1)) else {
                continue;
            };
            if let Some(account) = accounts.last_mut() {
                account.contact_names.insert(unesc(jid), unesc(name));
            }
        } else if let Some(rest) = line.strip_prefix("C\t") {
            let f: Vec<&str> = rest.split('\t').collect();
            if f.len() < 12 {
                continue;
            }
            let peer = unesc(f[11]);
            let Some(account) = accounts.last_mut() else {
                continue;
            };
            account.chats.push(Chat {
                name: unesc(f[0]),
                initials: unesc(f[1]),
                avatar: color(f[2]),
                status: unesc(f[3]),
                time: unesc(f[4]),
                preview: unesc(f[5]),
                unread: f[6].parse().unwrap_or(0),
                favorite: parse_flag(f.get(7)),
                private: parse_flag(f.get(8)),
                online: parse_flag(f.get(9)),
                group: parse_flag(f.get(10)),
                peer_id: if peer.is_empty() { None } else { Some(peer) },
                messages: Vec::new(),
            });
        } else if line.starts_with("M4\t")
            || line.starts_with("M3\t")
            || line.starts_with("M2\t")
            || line.starts_with("M\t")
        {
            let with_flags = line.starts_with("M4\t");
            let modern = with_flags || line.starts_with("M3\t") || line.starts_with("M2\t");
            let with_time = with_flags || line.starts_with("M3\t");
            let rest = line
                .strip_prefix(if with_flags {
                    "M4\t"
                } else if line.starts_with("M3\t") {
                    "M3\t"
                } else if line.starts_with("M2\t") {
                    "M2\t"
                } else {
                    "M\t"
                })
                .unwrap_or("");
            let f: Vec<&str> = rest.split('\t').collect();
            let minimum = if modern { 9 } else { 8 };
            if f.len() < minimum || (with_flags && f.len() < 11) {
                continue;
            }
            let some = |i: usize| -> Option<String> { f.get(i).map(|v| unesc(v)) };
            let (kind_index, extra_index) = if modern { (7, 8) } else { (6, 7) };
            let kind = match f.get(kind_index).copied().unwrap_or("T") {
                "F" => MessageKind::File {
                    name: some(extra_index).unwrap_or_default(),
                    meta: some(extra_index + 1).unwrap_or_default(),
                },
                "V" => MessageKind::Voice {
                    seconds: f.get(extra_index).and_then(|v| v.parse().ok()).unwrap_or(0),
                },
                "I" => MessageKind::Image {
                    caption: some(extra_index).unwrap_or_default(),
                },
                "L" => MessageKind::Link {
                    title: some(extra_index).unwrap_or_default(),
                    subtitle: some(extra_index + 1).unwrap_or_default(),
                },
                _ => MessageKind::Text,
            };
            let reaction = some(4).unwrap_or_default();
            let reply = some(5).unwrap_or_default();
            let msg = Message {
                id: if modern {
                    some(6).unwrap_or_default()
                } else {
                    String::new()
                },
                outgoing: parse_flag(f.first()),
                text: unesc(f[1]),
                time: unesc(f[2]),
                timestamp: if with_flags {
                    f.get(f.len() - 3).and_then(|v| v.parse().ok()).unwrap_or(0)
                } else if with_time {
                    f.last().and_then(|v| v.parse().ok()).unwrap_or(0)
                } else {
                    0
                },
                delivery: if modern {
                    Delivery::from_code(f[3].parse().unwrap_or(2))
                } else if parse_flag(f.get(3)) {
                    Delivery::Delivered
                } else {
                    Delivery::Pending
                },
                reaction: if reaction.is_empty() {
                    None
                } else {
                    Some(reaction)
                },
                reply: if reply.is_empty() { None } else { Some(reply) },
                kind,
                edited: with_flags && parse_flag(f.get(f.len() - 2)),
                deleted: with_flags && parse_flag(f.last()),
                born: 0.0,
            };
            if let Some(chat) = accounts.last_mut().and_then(|a| a.chats.last_mut()) {
                chat.messages.push(msg);
            }
        }
    }

    if accounts.is_empty() || display_name.is_empty() {
        return None;
    }
    for (i, a) in accounts.iter_mut().enumerate() {
        // Older builds saved chats but not the link flag. Their saved history
        // means the phone was linked before, so those accounts come back open.
        if legacy_login.get(i).copied().unwrap_or(false)
            && (!a.chats.is_empty() || !a.contact_names.is_empty())
        {
            a.logged_in = true;
        }
        if a.initials.trim().is_empty() {
            a.initials = initials_for(&a.name);
        }
        if a.avatar == Color32::TRANSPARENT {
            a.avatar = avatar_for_seed(&a.name);
        }
        if a.service_id.trim().is_empty() {
            a.service_id = format!("{}-{i}", a.kind.code());
        }
    }
    // The default flag is a saved quick pick. Startup opens a confirmed
    // WhatsApp account directly, without rewriting this saved file.
    Some(SavedState {
        accounts,
        display_name,
    })
}

pub fn load() -> Option<SavedState> {
    if let Some(saved) = fs::read_to_string(file_path()).ok().and_then(|s| parse(&s)) {
        return Some(saved);
    }
    // One-time move of state kept by older builds next to the source code.
    let legacy = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("data")
        .join("chat-history.txt");
    let saved = parse(&fs::read_to_string(legacy).ok()?)?;
    save(&saved.accounts, &saved.display_name);
    Some(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_accounts_keep_quick_pick_without_activation() {
        let mut account = crate::data::external_account(
            crate::data::AccountKind::Telegram,
            0,
            "https://example.invalid/",
        );
        assert!(!account.is_default);
        account.is_default = true; // a quick pick, not an active session
        let text = serialize(&[account], "You");
        let loaded = parse(&text).expect("saved state should parse");
        assert_eq!(loaded.accounts.len(), 1);
        // The flag survives as a shortcut, but nothing here activates it.
        assert!(loaded.accounts[0].is_default);
        assert!(!crate::data::empty_whatsapp_account(0).is_default);
    }

    #[test]
    fn contact_names_survive_save_and_load() {
        let mut account = crate::data::empty_whatsapp_account(0);
        account.contact_names.insert(
            "905337248863@s.whatsapp.net".to_owned(),
            "Ada Lovelace".to_owned(),
        );
        let text = serialize(&[account], "You");
        let loaded = parse(&text).expect("saved state should parse");
        assert_eq!(
            loaded.accounts[0]
                .contact_names
                .get("905337248863@s.whatsapp.net")
                .map(String::as_str),
            Some("Ada Lovelace")
        );
    }

    #[test]
    fn message_status_and_time_survive_save_and_load() {
        let mut account = crate::data::empty_whatsapp_account(0);
        let mut chat = Chat::whatsapp("Ada", "905337248863@s.whatsapp.net");
        let mut message = Message::text(" hello ", "10:20 AM", true);
        message.id = "abc123".to_owned();
        message.timestamp = 1_732_891_200;
        message.delivery = Delivery::Read;
        chat.messages.push(message);
        account.chats.push(chat);

        let loaded = parse(&serialize(&[account], "You")).expect("saved state should parse");
        let row = &loaded.accounts[0].chats[0].messages[0];
        assert_eq!(row.timestamp, 1_732_891_200);
        assert_eq!(row.delivery, Delivery::Read);
        assert_eq!(row.id, "abc123");
    }

    #[test]
    fn edits_and_revokes_survive_save_and_load() {
        let mut account = crate::data::empty_whatsapp_account(0);
        let mut chat = Chat::whatsapp("Ada", "905337248863@s.whatsapp.net");
        let mut edited = Message::text("hello revised", "10:20 AM", true);
        edited.id = "edit123".to_owned();
        edited.timestamp = 1_732_891_200;
        edited.edited = true;
        let mut revoked = Message::text("This message was deleted", "10:21 AM", true);
        revoked.id = "revoke123".to_owned();
        revoked.timestamp = 1_732_891_260;
        revoked.deleted = true;
        chat.messages.push(edited);
        chat.messages.push(revoked);
        account.chats.push(chat);

        let loaded = parse(&serialize(&[account], "You")).expect("saved state should parse");
        let rows = &loaded.accounts[0].chats[0].messages;
        assert_eq!(rows[0].text, "hello revised");
        assert!(rows[0].edited);
        assert_eq!(rows[1].text, "This message was deleted");
        assert!(rows[1].deleted);
        assert_eq!(rows[1].timestamp, 1_732_891_260);
    }

    #[test]
    fn confirmed_login_survives_save_and_load() {
        let mut account = crate::data::empty_whatsapp_account(0);
        assert!(!account.logged_in);
        account.logged_in = true;
        let loaded = parse(&serialize(&[account], "You")).expect("saved state should parse");
        assert!(loaded.accounts[0].logged_in);
    }

    #[test]
    fn saved_history_marks_an_older_account_as_returning() {
        // Older builds wrote A2 lines without a login flag.
        let text = "S2\tYou\twhatsapp\n\
            A2\twhatsapp\tWhatsApp\tWA\t0d8a72\t0\twhatsapp-0\t0\t1\n\
            C\tAda\tA\t0d8a72\tWhatsApp\t10:00\thello\t0\t0\t0\t0\t0\t905337248863@s.whatsapp.net\n";
        let loaded = parse(text).expect("legacy state should parse");
        assert!(loaded.accounts[0].logged_in);
        assert_eq!(loaded.accounts[0].chats.len(), 1);
    }

    #[test]
    fn attachment_messages_keep_their_saved_time() {
        use crate::data::MessageKind;

        let mut account = crate::data::empty_whatsapp_account(0);
        let mut chat = Chat::whatsapp("Ada", "905337248863@s.whatsapp.net");
        let mut message = Message::text("notes.pdf", "11:05 AM", true);
        message.kind = MessageKind::File {
            name: "notes.pdf".to_owned(),
            meta: "2 pages".to_owned(),
        };
        message.timestamp = 1_732_895_600;
        chat.messages.push(message);
        account.chats.push(chat);

        let loaded = parse(&serialize(&[account], "You")).expect("saved state should parse");
        let row = &loaded.accounts[0].chats[0].messages[0];
        assert_eq!(row.timestamp, 1_732_895_600);
        assert!(matches!(row.kind, MessageKind::File { .. }));
    }
}
