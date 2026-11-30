use eframe::egui::Color32;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Unread,
    Private,
    Favorites,
}

impl Filter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Unread => "Unread",
            Self::Private => "Private",
            Self::Favorites => "Favorites",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Delivery {
    Pending,
    Sent,
    Delivered,
    Read,
    Failed,
}

impl Delivery {
    pub fn from_code(code: u8) -> Self {
        match code {
            0 => Self::Pending,
            1 => Self::Sent,
            2 => Self::Delivered,
            3 => Self::Read,
            4 => Self::Failed,
            _ => Self::Delivered,
        }
    }

    pub fn code(self) -> u8 {
        match self {
            Self::Pending => 0,
            Self::Sent => 1,
            Self::Delivered => 2,
            Self::Read => 3,
            Self::Failed => 4,
        }
    }

    /// Short status text for a tooltip or a message detail row.
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "Sending",
            Self::Sent => "Sent",
            Self::Delivered => "Delivered",
            Self::Read => "Read",
            Self::Failed => "Not sent",
        }
    }

    /// Progress from waiting to read. Failures sit outside the scale so a
    /// later success or retry can replace them.
    fn rank(self) -> u8 {
        match self {
            Self::Failed => 0,
            Self::Pending => 1,
            Self::Sent => 2,
            Self::Delivered => 3,
            Self::Read => 4,
        }
    }

    /// Keep the furthest state a message reached: a late delivery echo must
    /// never erase a read receipt, and a retry must clear a failed mark.
    pub fn advance(current: Self, incoming: Self) -> Self {
        if incoming == Self::Failed {
            // Only an unconfirmed message can fail; never cross out a message
            // the phone has already confirmed or delivered.
            return if matches!(current, Self::Pending | Self::Failed) {
                Self::Failed
            } else {
                current
            };
        }
        if incoming.rank() > current.rank() {
            incoming
        } else {
            current
        }
    }
}

#[derive(Clone)]
pub enum MessageKind {
    Text,
    File { name: String, meta: String },
    Voice { seconds: u32 },
    Image { caption: String },
    Link { title: String, subtitle: String },
}

#[derive(Clone)]
pub struct Message {
    /// WhatsApp message id, or a local pending id before the phone confirms it.
    pub id: String,
    pub outgoing: bool,
    pub text: String,
    pub time: String,
    /// Unix seconds, used to keep chats in true last-message order.
    pub timestamp: i64,
    pub delivery: Delivery,
    pub reaction: Option<String>,
    pub reply: Option<String>,
    pub kind: MessageKind,
    /// The text was changed after sending; WhatsApp draws an "edited" label.
    pub edited: bool,
    /// The message was revoked; the original text is no longer shown.
    pub deleted: bool,
    /// Wall-clock time when this message appeared, for the entrance animation.
    /// Never saved: a reload should not replay old animations.
    pub born: f64,
}

impl Message {
    pub fn text(text: &str, time: &str, outgoing: bool) -> Self {
        Self {
            id: String::new(),
            outgoing,
            text: text.to_owned(),
            time: time.to_owned(),
            timestamp: 0,
            delivery: if outgoing {
                Delivery::Sent
            } else {
                Delivery::Delivered
            },
            reaction: None,
            reply: None,
            kind: MessageKind::Text,
            edited: false,
            deleted: false,
            born: 0.0,
        }
    }
}

/// Add an incoming message without losing repeats that happen in the same
/// minute. WhatsApp ids are the primary identity; older rows without an id
/// fall back to a content match so saved chats still merge cleanly.
pub fn merge_message(messages: &mut Vec<Message>, incoming: Message) -> bool {
    if !incoming.id.is_empty() {
        if let Some(existing) = messages
            .iter_mut()
            .find(|m| !m.id.is_empty() && m.id == incoming.id)
        {
            // An edit or revoke echo must not be undone by a later history
            // sync carrying the original text under the same WhatsApp id.
            if !existing.deleted && (!existing.edited || incoming.edited) {
                existing.text = incoming.text;
            }
            existing.edited |= incoming.edited;
            existing.deleted |= incoming.deleted;
            existing.time = incoming.time;
            existing.timestamp = incoming.timestamp.max(existing.timestamp);
            if incoming.outgoing {
                existing.delivery = Delivery::advance(existing.delivery, incoming.delivery);
            }
            return false;
        }
    } else if let Some(existing) = messages.iter_mut().find(|m| {
        m.id.is_empty()
            && m.outgoing == incoming.outgoing
            && m.text == incoming.text
            && (m.timestamp == incoming.timestamp || m.timestamp == 0 || incoming.timestamp == 0)
    }) {
        existing.timestamp = incoming.timestamp.max(existing.timestamp);
        if incoming.timestamp > 0 {
            existing.time = incoming.time;
        }
        return false;
    }
    messages.push(incoming);
    true
}

/// WhatsApp can attach a participant address to a message id in a receipt.
/// Comparing the id part keeps a status update tied to the right bubble.
pub fn same_message_id(left: &str, right: &str) -> bool {
    if left.is_empty() || right.is_empty() {
        return false;
    }
    if left == right {
        return true;
    }
    fn id_part(value: &str) -> &str {
        value.split('@').next().unwrap_or(value)
    }
    id_part(left) == id_part(right)
}

/// Apply a delivery receipt or the confirmed send id to a conversation.
pub fn mark_delivery(messages: &mut [Message], ids: &[String], delivery: Delivery) -> bool {
    let mut changed = false;
    for message in messages.iter_mut() {
        if ids.iter().any(|id| same_message_id(&message.id, id)) {
            let next = Delivery::advance(message.delivery, delivery);
            if next != message.delivery {
                message.delivery = next;
                changed = true;
            }
        }
    }
    changed
}

/// Case-insensitive search across a message's text, quote, reaction and any
/// attachment label, matching ZapFast's in-chat search behaviour.
pub fn message_matches(message: &Message, query: &str) -> bool {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    let haystack = format!(
        "{} {} {} {}",
        message.text,
        message.reply.as_deref().unwrap_or(""),
        message.reaction.as_deref().unwrap_or(""),
        match &message.kind {
            MessageKind::Text => "",
            MessageKind::File { name, .. } => name,
            MessageKind::Voice { .. } => "voice message",
            MessageKind::Image { caption } => caption,
            MessageKind::Link { title, .. } => title,
        }
    )
    .to_lowercase();
    haystack.contains(&needle)
}

/// A readable, portable file name for a saved chat transcript.
pub fn safe_file_part(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            if out.len() < 48 {
                out.push(ch);
            }
        } else if ch.is_whitespace() && out.len() < 48 {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "chat".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Plain text export of one locally stored conversation.
pub fn chat_transcript(name: &str, messages: &[Message]) -> String {
    let mut out = format!("Carbon chat: {name}\n");
    for message in messages {
        let who = if message.outgoing { "You" } else { name };
        let status = if message.outgoing && message.delivery != Delivery::Delivered {
            format!(" ({})", message.delivery.label())
        } else {
            String::new()
        };
        let body = if message.deleted {
            "This message was deleted".to_owned()
        } else {
            message.text.clone()
        };
        let marker = if message.edited && !message.deleted {
            " (edited)"
        } else {
            ""
        };
        out.push_str(&format!(
            "[{}] {}: {}{}{}\n",
            message.time, who, body, marker, status
        ));
    }
    out
}

#[derive(Clone)]
pub struct Chat {
    pub name: String,
    pub initials: String,
    pub avatar: Color32,
    pub status: String,
    pub time: String,
    pub preview: String,
    pub unread: usize,
    pub favorite: bool,
    pub private: bool,
    pub online: bool,
    pub group: bool,
    /// WhatsApp JID for a real conversation; None before the account is linked.
    pub peer_id: Option<String>,
    pub messages: Vec<Message>,
}

impl Chat {
    fn new(name: &str, initials: &str, avatar: Color32, time: &str, preview: &str) -> Self {
        Self {
            name: name.to_owned(),
            initials: initials.to_owned(),
            avatar,
            status: "online".to_owned(),
            time: time.to_owned(),
            preview: preview.to_owned(),
            unread: 0,
            favorite: false,
            private: false,
            online: true,
            group: false,
            peer_id: None,
            messages: Vec::new(),
        }
    }

    /// A real WhatsApp conversation, addressed by its JID.
    pub fn whatsapp(name: &str, jid: &str) -> Self {
        let mut chat = Self::new(
            name,
            &initials_for(name),
            avatar_for_seed(jid),
            "now",
            "Say hello",
        );
        chat.status = if jid.contains("@g.us") {
            "WhatsApp group".to_owned()
        } else {
            "WhatsApp".to_owned()
        };
        chat.online = jid.contains("@g.us");
        chat.group = jid.contains("@g.us");
        chat.peer_id = Some(jid.to_owned());
        chat
    }

    /// Newest real message time, or the saved timestamp for an empty chat.
    pub fn last_timestamp(&self) -> i64 {
        self.messages.iter().map(|m| m.timestamp).max().unwrap_or(0)
    }
}

/// Stable, friendly colour for a device id.
pub fn avatar_for_seed(seed: &str) -> Color32 {
    let hash = seed
        .bytes()
        .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    c(0x2f_7d_8f ^ (hash & 0x00_7f_7f_7f))
}

pub fn initials_for(name: &str) -> String {
    let mut out = String::new();
    for word in name.split_whitespace() {
        if let Some(ch) = word.chars().next() {
            if ch.is_alphanumeric() {
                out.push(ch);
            }
        }
        if out.chars().count() == 2 {
            break;
        }
    }
    if out.is_empty() {
        // fallback to first chars of raw string (for numbers)
        for ch in name.chars().filter(|c| c.is_alphanumeric()) {
            out.push(ch);
            if out.chars().count() == 2 {
                break;
            }
        }
    }
    if out.is_empty() {
        out.push('?');
    }
    out.to_uppercase()
}

/// Prefer a readable name over a raw number/JID.
pub fn friendly_contact_name(name: Option<&str>, jid: &str) -> String {
    let fallback = friendly_number(jid);
    let Some(name) = name.map(str::trim).filter(|n| !n.is_empty()) else {
        return fallback;
    };
    // If name is just the raw JID/user/number, prefer formatted number.
    let jid_user = jid.split('@').next().unwrap_or(jid);
    let digits_only = name
        .chars()
        .all(|c| c.is_ascii_digit() || c == '+' || c == ' ' || c == '-');
    if name == jid || name == jid_user || (digits_only && name.chars().any(|c| c.is_ascii_digit()))
    {
        return fallback;
    }
    name.to_owned()
}

/// WhatsApp sends some contact ids as a bare number and others as a full JID.
/// Normalize both to the full form used by chat peer ids.
pub fn normalize_jid(jid: &str) -> String {
    let jid = jid.trim();
    if jid.is_empty() {
        return String::new();
    }
    if jid.contains('@') {
        jid.to_owned()
    } else {
        format!("{jid}@s.whatsapp.net")
    }
}

pub fn friendly_number(jid: &str) -> String {
    let user = jid.split('@').next().unwrap_or(jid);
    let digits: String = user.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        user.to_owned()
    } else {
        format!("+{digits}")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AccountKind {
    WhatsApp,
    Signal,
    Telegram,
    Instagram,
    Messenger,
    Teams,
}

impl AccountKind {
    /// Services that live in their own app or web window rather than in the
    /// companion's WhatsApp session.
    pub const EXTERNAL: [AccountKind; 5] = [
        Self::Signal,
        Self::Telegram,
        Self::Instagram,
        Self::Messenger,
        Self::Teams,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::WhatsApp => "WhatsApp",
            Self::Signal => "Signal",
            Self::Telegram => "Telegram",
            Self::Instagram => "Instagram",
            Self::Messenger => "Messenger",
            Self::Teams => "Teams",
        }
    }
    pub fn code(self) -> &'static str {
        match self {
            Self::WhatsApp => "whatsapp",
            Self::Signal => "signal",
            Self::Telegram => "telegram",
            Self::Instagram => "instagram",
            Self::Messenger => "messenger",
            Self::Teams => "teams",
        }
    }
    pub fn from_code(code: &str) -> Self {
        match code {
            "signal" => Self::Signal,
            "telegram" => Self::Telegram,
            "instagram" => Self::Instagram,
            "messenger" => Self::Messenger,
            "teams" => Self::Teams,
            _ => Self::WhatsApp,
        }
    }
    pub fn is_whatsapp(self) -> bool {
        self == Self::WhatsApp
    }
    /// Plain-text initials for the account avatar (no logos are used).
    pub fn short(self) -> &'static str {
        match self {
            Self::WhatsApp => "WA",
            Self::Signal => "SG",
            Self::Telegram => "TG",
            Self::Instagram => "IG",
            Self::Messenger => "MS",
            Self::Teams => "TM",
        }
    }
    pub fn color(self) -> u32 {
        match self {
            Self::WhatsApp => 0x0d_8a_72,
            Self::Signal => 0x3a_76_6f,
            Self::Telegram => 0x38_8a_bd,
            Self::Instagram => 0x9b_5b_b4,
            Self::Messenger => 0x2f_79_e8,
            Self::Teams => 0x46_4e_b8,
        }
    }
    pub fn default_url(self) -> &'static str {
        match self {
            Self::Signal => "https://signal.org/download/",
            Self::Telegram => "https://web.telegram.org/",
            Self::Instagram => "https://www.instagram.com/direct/inbox/",
            Self::Messenger => "https://www.messenger.com/",
            Self::Teams => "https://teams.cloud.microsoft/",
            Self::WhatsApp => "",
        }
    }
}

#[derive(Clone)]
pub struct Account {
    pub kind: AccountKind,
    pub name: String,
    pub initials: String,
    pub avatar: Color32,
    pub chats: Vec<Chat>,
    /// For WhatsApp: store/db id. For Teams: URL.
    pub service_id: String,
    /// Per-account options: silence its notifications and mark it as a quick pick.
    pub muted: bool,
    pub is_default: bool,
    /// True once a phone has confirmed this companion. Returning accounts open
    /// their saved chats straight away; only new or unlinked ones scan a code.
    pub logged_in: bool,
    /// JID -> readable contact name learned from history sync, push names and
    /// address-book entries. Kept separately from chats so a name that arrives
    /// before its conversation still applies when the chat is created later.
    pub contact_names: BTreeMap<String, String>,
}

impl Account {
    /// Best available display name for a WhatsApp JID. Saved contact names win
    /// over conversation names, and raw numbers never win over either.
    pub fn contact_display_name(&self, jid: &str, fallback: Option<&str>) -> String {
        let number = friendly_number(jid);
        for candidate in [self.contact_names.get(jid).map(String::as_str), fallback]
            .into_iter()
            .flatten()
        {
            let name = friendly_contact_name(Some(candidate), jid);
            if name != number {
                return name;
            }
        }
        number
    }
}

fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub fn empty_whatsapp_account(id: usize) -> Account {
    let name = if id == 0 {
        "WhatsApp".to_owned()
    } else {
        format!("WhatsApp {}", id + 1)
    };
    Account {
        kind: AccountKind::WhatsApp,
        initials: initials_for(&name),
        avatar: c(0x0d_8a_72),
        name,
        chats: Vec::new(),
        service_id: format!("whatsapp-{id}"),
        muted: false,
        // A new account never becomes an active session by itself.
        is_default: false,
        logged_in: false,
        contact_names: BTreeMap::new(),
    }
}

pub fn external_account(kind: AccountKind, id: usize, url: &str) -> Account {
    let label = kind.label();
    let name = if id == 0 {
        label.to_owned()
    } else {
        format!("{} {}", label, id + 1)
    };
    Account {
        kind,
        initials: kind.short().to_owned(),
        avatar: c(kind.color()),
        name,
        chats: Vec::new(),
        service_id: if url.trim().is_empty() {
            kind.default_url().to_owned()
        } else {
            url.trim().to_owned()
        },
        muted: false,
        is_default: false,
        logged_in: false,
        contact_names: BTreeMap::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_chat_search_finds_text_quotes_and_reactions() {
        let mut message = msg("a", "Meeting at noon", false, 100);
        assert!(message_matches(&message, "MEETING"));
        assert!(!message_matches(&message, "pizza"));
        assert!(message_matches(&message, "   "));
        message.reply = Some("Original plan".to_owned());
        message.reaction = Some("👍".to_owned());
        assert!(message_matches(&message, "original"));
        assert!(message_matches(&message, "👍"));
    }

    #[test]
    fn exported_transcript_has_sender_and_status() {
        let mut message = msg("a", "Hello", true, 100);
        message.time = "12:30".to_owned();
        message.delivery = Delivery::Read;
        let text = chat_transcript("Ada", &[message]);
        assert!(text.contains("Carbon chat: Ada"));
        assert!(text.contains("[12:30] You: Hello (Read)"));
    }

    #[test]
    fn file_names_stay_portable() {
        assert_eq!(safe_file_part("Ada Lovelace/Design"), "Ada_LovelaceDesign");
        assert_eq!(safe_file_part("///"), "chat");
    }

    #[test]
    fn saved_contact_name_beats_a_numeric_conversation_name() {
        let mut account = empty_whatsapp_account(0);
        let jid = "905337248863@s.whatsapp.net";
        account
            .contact_names
            .insert(jid.to_owned(), "Ada Lovelace".to_owned());
        assert_eq!(
            account.contact_display_name(jid, Some("+905337248863")),
            "Ada Lovelace"
        );
        // An unmatched JID still falls back to the conversation name/number.
        let other = "905446900510@s.whatsapp.net";
        assert_eq!(
            account.contact_display_name(other, Some("+905446900510")),
            "+905446900510"
        );
    }

    #[test]
    fn service_account_codes_round_trip() {
        for kind in AccountKind::EXTERNAL {
            assert_eq!(AccountKind::from_code(kind.code()), kind);
            let account = external_account(kind, 3, "");
            assert_eq!(account.kind, kind);
            assert!(account.service_id.starts_with("http"));
            assert!(!account.initials.is_empty());
        }
    }

    fn msg(id: &str, text: &str, outgoing: bool, timestamp: i64) -> Message {
        let mut m = Message::text(text, "10:30 AM", outgoing);
        m.id = id.to_owned();
        m.timestamp = timestamp;
        m
    }

    #[test]
    fn repeated_text_in_one_minute_is_kept_when_ids_differ() {
        let mut messages = Vec::new();
        assert!(merge_message(&mut messages, msg("a", "ok", false, 100)));
        assert!(merge_message(&mut messages, msg("b", "ok", false, 110)));
        assert_eq!(messages.len(), 2);
    }

    #[test]
    fn redelivered_same_id_updates_instead_of_duplicating() {
        let mut messages = Vec::new();
        assert!(merge_message(&mut messages, msg("a", "hello", false, 100)));
        assert!(!merge_message(
            &mut messages,
            msg("a", "hello edited", false, 100)
        ));
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].text, "hello edited");
    }

    #[test]
    fn edits_and_revokes_survive_a_later_history_echo() {
        let mut messages = Vec::new();
        assert!(merge_message(&mut messages, msg("a", "hello", true, 100)));
        messages[0].text = "hello revised".to_owned();
        messages[0].edited = true;
        assert!(!merge_message(&mut messages, msg("a", "hello", true, 100)));
        assert_eq!(messages[0].text, "hello revised");
        assert!(messages[0].edited);

        messages[0].text = "This message was deleted".to_owned();
        messages[0].edited = false;
        messages[0].deleted = true;
        assert!(!merge_message(
            &mut messages,
            msg("a", "hello revised", true, 100)
        ));
        assert_eq!(messages[0].text, "This message was deleted");
        assert!(messages[0].deleted);
    }

    #[test]
    fn receipts_only_change_matching_messages() {
        let mut messages = vec![msg("a", "one", true, 100), msg("b", "two", true, 101)];
        messages[0].delivery = Delivery::Pending;
        assert!(mark_delivery(
            &mut messages,
            &["a".to_owned()],
            Delivery::Read
        ));
        assert_eq!(messages[0].delivery, Delivery::Read);
        assert_eq!(messages[1].delivery, Delivery::Sent);
    }

    #[test]
    fn receipt_with_participant_suffix_still_updates_the_status() {
        let mut messages = vec![msg("abc123", "one", true, 100)];
        messages[0].delivery = Delivery::Sent;
        assert!(mark_delivery(
            &mut messages,
            &["abc123@s.whatsapp.net".to_owned()],
            Delivery::Delivered
        ));
        assert_eq!(messages[0].delivery, Delivery::Delivered);
        assert!(!same_message_id("abc123", "another-id"));
    }

    #[test]
    fn a_late_echo_never_erases_read_status() {
        let mut messages = vec![msg("a", "one", true, 100)];
        messages[0].delivery = Delivery::Read;
        assert!(!merge_message(&mut messages, msg("a", "one", true, 100)));
        assert_eq!(messages[0].delivery, Delivery::Read);
        assert!(!mark_delivery(
            &mut messages,
            &["a".to_owned()],
            Delivery::Delivered
        ));
        assert_eq!(messages[0].delivery, Delivery::Read);
    }

    #[test]
    fn delivery_moves_from_one_tick_to_two_grey_to_two_blue() {
        let mut messages = vec![msg("a", "one", true, 100)];
        messages[0].delivery = Delivery::Pending;
        assert!(mark_delivery(
            &mut messages,
            &["a".to_owned()],
            Delivery::Sent
        ));
        assert_eq!(messages[0].delivery, Delivery::Sent);
        // A repeated "sent" ack must not grant the second tick.
        assert!(!mark_delivery(
            &mut messages,
            &["a".to_owned()],
            Delivery::Sent
        ));
        assert_eq!(messages[0].delivery, Delivery::Sent);
        assert!(mark_delivery(
            &mut messages,
            &["a".to_owned()],
            Delivery::Delivered
        ));
        assert_eq!(messages[0].delivery, Delivery::Delivered);
        assert!(mark_delivery(
            &mut messages,
            &["a".to_owned()],
            Delivery::Read
        ));
        assert_eq!(messages[0].delivery, Delivery::Read);
        assert!(!mark_delivery(
            &mut messages,
            &["a".to_owned()],
            Delivery::Delivered
        ));
        assert_eq!(messages[0].delivery, Delivery::Read);
    }

    #[test]
    fn failures_clear_on_retry_and_all_states_have_labels() {
        let mut messages = vec![msg("a", "one", true, 100)];
        messages[0].delivery = Delivery::Pending;
        assert!(mark_delivery(
            &mut messages,
            &["a".to_owned()],
            Delivery::Failed
        ));
        assert_eq!(messages[0].delivery, Delivery::Failed);
        assert!(mark_delivery(
            &mut messages,
            &["a".to_owned()],
            Delivery::Sent
        ));
        assert_eq!(messages[0].delivery, Delivery::Sent);
        for state in [
            Delivery::Pending,
            Delivery::Sent,
            Delivery::Delivered,
            Delivery::Read,
            Delivery::Failed,
        ] {
            assert!(!state.label().is_empty());
        }
    }
}
