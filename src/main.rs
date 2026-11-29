mod data;
mod state;
mod theme;
mod wa;

use data::{
    external_account, friendly_contact_name, initials_for, mark_delivery,
    merge_message, Account, AccountKind, Chat, Delivery, Filter, Message, MessageKind,
};
use eframe::egui::{
    self, Align, Align2, Color32, Context, CornerRadius, FontId, Frame, Layout, Margin, Pos2,
    Rect, RichText, ScrollArea, Sense, Shape, Stroke, TextStyle, TextEdit, TextureHandle, Ui,
    UiBuilder, Vec2, Window,
};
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
    qr: Option<String>,
    qr_texture: Option<(String, TextureHandle)>,
}

struct ChatApp {
    accounts: Vec<Account>,
    wa_accounts: Vec<Option<WaAccount>>, // aligned with accounts
    account: usize,
    /// No account is active on launch; the person chooses one from the empty screen.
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
    /// JID and expiry of the last "typing" presence, shown in the chat header.
    typing: Option<(String, f64)>,
    anim_t: f64,
}

impl ChatApp {
    fn new(ctx: &Context, shot: Option<Shot>) -> Self {
        let (mut accounts, display_name) = match state::load() {
            Some(saved) => (saved.accounts, saved.display_name),
            None => (
                vec![data::empty_whatsapp_account(0)],
                std::env::var("USER").unwrap_or_else(|_| "You".to_owned()),
            ),
        };
        for account in &mut accounts {
            if account.kind == AccountKind::WhatsApp {
                // Scan-first privacy: nothing from a previous session is kept
                // in memory or on disk until the phone is scanned again.
                account.chats.clear();
                account.contact_names.clear();
            }
            if account.initials.trim().is_empty() {
                account.initials = initials_for(&account.name);
            }
        }
        let mut wa_accounts = Vec::new();
        for (i, a) in accounts.iter().enumerate() {
            wa_accounts.push(Self::start_wa_for(a, i));
        }
        // A saved "default" is only a shortcut in the chooser. Startup never
        // activates it: the app opens on an empty session instead.
        let fallback_account = accounts
            .iter()
            .position(|a| a.is_default)
            .unwrap_or(0);
        let mut app = Self {
            accounts,
            wa_accounts,
            account: fallback_account,
            session_active: false,
            chat: String::new(),
            filter: Filter::All,
            search: String::new(),
            draft: String::new(),
            theme: ThemeChoice::Amoled,
            applied_theme: None,
            font_scale: 1.06,
            cozy: true,
            settings_open: false,
            settings_page: SettingsPage::Appearance,
            account_menu: false,
            new_chat_open: false,
            attach_open: false,
            chat_menu_open: false,
            adding_whatsapp: None,
            menu_opened_this_frame: false,
            focused_message: None,
            playing_voice: None,
            hide_previews: false,
            notifications: true,
            sound: true,
            enter_sends: true,
            app_lock: false,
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
            typing: None,
            anim_t: 0.0,
        };
        app.setup_style(ctx);
        app.persist();
        app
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
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("data")
            .join(format!("{id}.db"));
        // A stored companion link would reconnect without a scan. Erase it so
        // every launch begins with a fresh QR code and no chat history.
        wa::remove_store_files(&path);
        let fallback = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("data")
            .join(format!("wa-fallback-{idx}.db"));
        wa::remove_store_files(&fallback);
        match WhatsApp::start(path) {
            Ok(wa) => Some(WaAccount {
                wa,
                status: "Opening WhatsApp…".to_owned(),
                paired: false,
                qr: None,
                qr_texture: None,
            }),
            Err(err) => Some(WaAccount {
                wa: WhatsApp::start(fallback).expect("wa"),
                status: format!("Could not start: {err}"),
                paired: false,
                qr: None,
                qr_texture: None,
            }),
        }
    }

    fn persist(&self) {
        state::save(&self.accounts, &self.display_name, "whatsapp");
    }

    /// A WhatsApp account may only show chat content after a successful scan.
    fn wa_paired(&self, ai: usize) -> bool {
        self.wa_accounts
            .get(ai)
            .and_then(|w| w.as_ref())
            .is_some_and(|w| w.paired)
    }

    /// Drop every trace of chat content for one account until the next scan.
    fn clear_account_history(&mut self, ai: usize) {
        if let Some(account) = self.accounts.get_mut(ai) {
            account.chats.clear();
            account.contact_names.clear();
        }
        if self.account == ai {
            self.chat.clear();
        }
        self.focused_message = None;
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
            self.accounts[account].chats.insert(0, Chat::whatsapp(&name, jid));
            0
        };
        self.chat = self.accounts[account].chats[idx].name.clone();
        self.accounts[account].chats[idx].unread = 0;
        self.focused_message = None;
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
        if self.account == account_idx && !self.accounts[account_idx].chats.iter().any(|c| c.name == self.chat) {
            self.chat = self.accounts[account_idx].chats.first().map(|c| c.name.clone()).unwrap_or_else(|| current_name);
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
                self.accounts[account_idx].chats.insert(0, Chat::whatsapp(name, chat_jid));
                0
            }
        };
        let selected = self.account == account_idx && self.chat == self.accounts[account_idx].chats[index].name;
        let text = message.text.clone();
        let time = message.time.clone();
        let now = ctx.input(|i| i.time);
        let resolved = self.accounts[account_idx].contact_display_name(chat_jid, Some(name));
        let mut incoming = Message::text(&text, &time, message.outgoing);
        incoming.id = message.id.clone();
        incoming.timestamp = message.timestamp;
        incoming.delivery = if message.outgoing {
            Delivery::Sent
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
            let echoed = message.outgoing && chat.messages.iter_mut().any(|row| {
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
                    row.delivery = Delivery::advance(row.delivery, Delivery::Sent);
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
            if self.accounts[ai].kind != AccountKind::WhatsApp { continue; }
            let mut events = Vec::new();
            if let Some(wa) = self.wa_accounts.get_mut(ai).and_then(|w| w.as_mut()) {
                while let Some(event) = wa.wa.try_recv() { events.push(event); }
            }
            for event in events {
                // Only QR/status/link-state events may pass before a scan.
                // Chat content is ignored until PairSuccess unlocks the account.
                let state_event = matches!(
                    &event,
                    UiEvent::Qr(_) | UiEvent::Status(_) | UiEvent::Paired
                        | UiEvent::Unlinked | UiEvent::QrExpired
                );
                if !state_event && !self.wa_paired(ai) {
                    continue;
                }
                match event {
                    UiEvent::Qr(code) => if let Some(wa)=self.wa_accounts[ai].as_mut() { wa.qr_texture=None; wa.qr=Some(code); wa.paired=false; },
                    UiEvent::Status(text) => if let Some(wa)=self.wa_accounts[ai].as_mut() { wa.status=text; },
                    UiEvent::Paired => {
                        // Start from an empty chat model even if a late event
                        // arrived before the scan completed.
                        self.clear_account_history(ai);
                        if let Some(wa)=self.wa_accounts[ai].as_mut() { wa.paired=true; wa.qr=None; wa.qr_texture=None; }
                        if self.adding_whatsapp == Some(ai) { self.adding_whatsapp = None; }
                        changed = true;
                    },
                    UiEvent::Unlinked | UiEvent::QrExpired => {
                        self.clear_account_history(ai);
                        if let Some(wa)=self.wa_accounts[ai].as_mut() { wa.paired=false; wa.qr=None; wa.qr_texture=None; }
                        changed = true;
                    },
                    UiEvent::Chats(chats) => { self.merge_chats(ai, chats); changed = true; },
                    UiEvent::Message { chat, name, group, message } => { self.add_wa_message(ai, &chat, &name, group, message, ctx); changed = true; },
                    UiEvent::Sent { chat, local_id, real_id } => {
                        if let Some(c) = self.accounts[ai].chats.iter_mut().find(|c| c.peer_id.as_deref()==Some(chat.as_str())) {
                            if let Some(row) = c.messages.iter_mut().find(|m| m.id == local_id) {
                                row.id = real_id;
                                row.delivery = Delivery::advance(row.delivery, Delivery::Sent);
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
                    UiEvent::Receipt { chat, ids, read } => {
                        if let Some(c) = self.accounts[ai].chats.iter_mut().find(|c| c.peer_id.as_deref()==Some(chat.as_str())) {
                            let delivery = if read { Delivery::Read } else { Delivery::Delivered };
                            changed |= mark_delivery(&mut c.messages, &ids, delivery);
                        }
                    }
                    UiEvent::Typing { chat, active } => {
                        if active { self.typing = Some((chat, ctx.input(|i| i.time) + 4.0)); }
                        else if self.typing.as_ref().is_some_and(|(jid, _)| jid == &chat) { self.typing = None; }
                        ctx.request_repaint();
                    }
                    UiEvent::ContactName { jid, name } => {
                        let cleaned = name.trim();
                        if cleaned.is_empty() { continue; }
                        let jid = data::normalize_jid(&jid);
                        let normalized = friendly_contact_name(Some(cleaned), &jid);
                        let account = &mut self.accounts[ai];
                        if account.contact_names.get(&jid) != Some(&normalized) {
                            account.contact_names.insert(jid.clone(), normalized.clone());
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
        if changed { self.persist(); }
    }

    fn qr_texture_for(&mut self, ai: usize, ctx: &Context, code: &str) -> Option<TextureHandle> {
        if let Some((cached, texture)) = self.wa_accounts.get(ai).and_then(|w| w.as_ref()).and_then(|w| w.qr_texture.as_ref()) {
            if cached == code { return Some(texture.clone()); }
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
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [side, side],
            &pixels,
        );
        let texture = ctx.load_texture(format!("whatsapp-qr-{ai}"), image, egui::TextureOptions::NEAREST);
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
        let header = Rect::from_min_max(
            rect.min,
            Pos2::new(rect.max.x, rect.min.y + header_h),
        );
        ui.painter().rect_filled(header, 0.0, p.panel);
        ui.painter().line_segment(
            [
                Pos2::new(rect.min.x, header.max.y),
                Pos2::new(rect.max.x, header.max.y),
            ],
            Stroke::new(1.0, p.border),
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
                    self.settings_page = SettingsPage::Accounts;
                    self.settings_open = true;
                }
            });
            ui.add_space(20.0);
            ui.label(RichText::new("Saved accounts").strong().color(p.text));
            if entries.is_empty() {
                ui.label(RichText::new("No accounts saved yet").color(p.dim));
            } else {
                ScrollArea::vertical().max_height(190.0).show(ui, |ui| {
                    for (i, name, service, initials) in entries {
                        let row = ui.allocate_exact_size(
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
                        let shown = clipped_text(
                            ui,
                            &name,
                            font.clone(),
                            (row.width() - 150.0).max(40.0),
                        );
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
                        ui.painter().rect_filled(button, CornerRadius::same(8), p.accent_soft);
                        ui.painter().text(
                            button.center(),
                            Align2::CENTER_CENTER,
                            "Open",
                            FontId::proportional(12.5 * scale),
                            p.accent,
                        );
                        let clicked = ui
                            .interact(button, ui.id().with(("open_empty_account", i)), Sense::click())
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
        } else { (None, "WhatsApp not available".to_owned()) };
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(&self.accounts[ai].name).size(24.0 * self.font_scale).color(p.accent).strong());
            ui.add_space(8.0);
            ui.label(RichText::new("Link your phone").size(18.0 * self.font_scale).color(p.text));
            ui.add_space(10.0);
            ui.label(RichText::new("On your phone: WhatsApp → Linked Devices → Link a Device").color(p.secondary));
            ui.add_space(18.0);
            match code.as_deref().and_then(|c| self.qr_texture_for(ai, ui.ctx(), c)) {
                Some(texture) => { ui.add(egui::Image::from_texture(&texture).fit_to_exact_size(Vec2::splat(256.0))); }
                None => { ui.add_space(256.0); ui.label(RichText::new("Waiting for a QR code…").color(p.dim)); }
            }
            ui.add_space(12.0);
            ui.label(RichText::new(status).color(p.secondary));
            ui.add_space(8.0);
            if ui.button("Get a new code").clicked() {
                if let Some(wa) = self.wa_accounts.get_mut(ai).and_then(|w| w.as_mut()) {
                    wa.wa.relink(); wa.qr=None; wa.qr_texture=None; wa.status="Preparing a fresh link code…".to_owned();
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
            ui.label(RichText::new("Codes refresh automatically while this window is open.").small().color(p.dim));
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

    /// Opening an account is always an explicit action, never a startup side effect.
    fn activate_account(&mut self, i: usize) {
        if i >= self.accounts.len() {
            self.session_active = false;
            return;
        }
        self.account = i;
        self.chat = self.accounts[i]
            .chats
            .first()
            .map(|c| c.name.clone())
            .unwrap_or_default();
        self.session_active = true;
        self.account_menu = false;
        self.focused_message = None;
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

    fn dismiss_overlays(&mut self, ctx: &Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.account_menu = false;
            self.new_chat_open = false;
            self.attach_open = false;
            self.chat_menu_open = false;
            self.settings_open = false;
            self.rename_account = None;
            ctx.request_repaint();
        }
    }

    fn cancel_adding_whatsapp(&mut self, ctx: &Context) {
        let Some(idx) = self.adding_whatsapp else { return; };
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
        let body = text.unwrap_or_else(|| self.draft.trim().to_owned());
        if body.is_empty() && kind.is_none() {
            return;
        }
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
        let kind = kind.unwrap_or(MessageKind::Text);
        let time = chrono_like_time();
        let now = ctx.input(|i| i.time);
        let local_id = format!("local-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos());
        let jid = self.chat().and_then(|c| c.peer_id.clone());
        let (delivery, note) = match jid.as_deref() {
            Some(jid) => match self.wa_accounts.get(ai).and_then(|w| w.as_ref()) {
                Some(wa) => match wa.wa.send(jid, &body, &local_id) {
                    Ok(()) => (Delivery::Pending, "Sent through WhatsApp".to_owned()),
                    Err(err) => (Delivery::Failed, format!("Not sent: {err}")),
                },
                None => (Delivery::Failed, "WhatsApp is not available".to_owned()),
            },
            None => (Delivery::Failed, "Select a WhatsApp chat to send messages".to_owned()),
        };
        if let Some(c) = self.chat_mut() {
            let mut row = Message::text(&body, &time, true);
            row.id = local_id;
            row.timestamp = now_secs();
            row.delivery = delivery;
            row.kind = kind;
            row.born = now;
            c.messages.push(row);
            c.preview = if body.is_empty() { "Attachment".to_owned() } else { body };
            c.time = time;
        }
        self.draft.clear();
        self.focused_message = None;
        self.attach_open = false;
        self.persist();
        if self.notifications { self.notify(note, ctx); }
    }

    fn logic(&mut self, ctx: &Context) {
        self.setup_style(ctx);
        self.dismiss_overlays(ctx);
        self.handle_wa_events(ctx);
        let now = ctx.input(|i| i.time);
        self.anim_t = now;
        let animating = self
            .accounts
            .iter()
            .flat_map(|a| &a.chats)
            .flat_map(|c| &c.messages)
            .any(|m| m.born > 0.0 && now - m.born < 0.55);
        let typing_live = self.typing.as_ref().is_some_and(|(_, until)| *until > now);
        // subtle ambient animation for account chips / toasts
        ctx.request_repaint_after(std::time::Duration::from_millis(if animating || typing_live { 33 } else { 500 }));
        if !typing_live && self.typing.is_some() { self.typing = None; }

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
                let left = Rect::from_min_max(
                    full.min,
                    Pos2::new(full.min.x + divider, full.max.y),
                );
                let right = Rect::from_min_max(
                    Pos2::new(left.max.x, full.min.y),
                    full.max,
                );
                ui.painter().rect_filled(full, 0.0, p.chat);
                if !self.session_active {
                    self.draw_empty_session(ui, full, p);
                } else {
                    ui.painter().rect_filled(left, 0.0, p.panel);
                    ui.painter().line_segment(
                        [
                            Pos2::new(left.max.x, full.min.y),
                            Pos2::new(left.max.x, full.max.y),
                        ],
                        Stroke::new(1.0, p.border),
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
                            let paired = self.wa_accounts.get(self.account).and_then(|w| w.as_ref()).is_some_and(|w| w.paired);
                            if paired { self.draw_conversation(&mut right_ui, right, p); } else { self.draw_link_screen(&mut right_ui, right, p); }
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
        let picker = Rect::from_min_max(
            Pos2::new(header.min.x + 10.0, header.min.y + 38.0),
            Pos2::new(header.min.x + 170.0, header.min.y + 70.0),
        );
        let picker_click = ui.interact(picker, ui.id().with("account_picker"), Sense::click());
        let picker_fill = if picker_click.hovered() {
            p.surface_hover
        } else {
            p.surface
        };
        ui.painter().rect_filled(
            Rect::from_min_max(
                Pos2::new(header.min.x + 52.0, header.min.y + 40.0),
                Pos2::new(header.min.x + 166.0, header.min.y + 68.0),
            ),
            CornerRadius::same(10),
            picker_fill,
        );
        chip_avatar(ui.painter(), Pos2::new(header.min.x + 32.0, header.min.y + 54.0), 18.0, me.avatar, p.accent, &me.initials, self.font_scale);
        let chip_name = clipped_text(ui, &me.name, FontId::proportional(13.5 * self.font_scale), 84.0);
        ui.painter().text(
            Pos2::new(header.min.x + 62.0, header.min.y + 54.0),
            Align2::LEFT_CENTER,
            &chip_name,
            FontId::proportional(13.5 * self.font_scale),
            p.text,
        );
        ui.painter().text(
            Pos2::new(header.min.x + 154.0, header.min.y + 54.0),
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
        let icon_pts = [header.max.x - 44.0, header.max.x - 84.0, header.max.x - 124.0];
        icon_plus(ui.painter(), Pos2::new(icon_pts[0], icon_y), p.secondary);
        icon_menu(ui.painter(), Pos2::new(icon_pts[1], icon_y), p.secondary);
        icon_search(ui.painter(), Pos2::new(icon_pts[2], icon_y), p.secondary, 6.0);
        for (i, x) in icon_pts.iter().enumerate() {
            let r = Rect::from_center_size(Pos2::new(*x, icon_y), Vec2::splat(38.0));
            let resp = ui.interact(r, ui.id().with(("top_icon", i)), Sense::click());
            if i == 0 { let _ = resp.clone().on_hover_text("Add account / start chat"); }
            if resp.clicked() {
                match i {
                    0 => self.new_chat_open = true,
                    1 => { self.settings_page = SettingsPage::Accounts; self.settings_open = true; }
                    _ => ui.ctx().memory_mut(|m| m.request_focus(egui::Id::new("chat_search"))),
                }
            }
        }

        // Scan-first privacy: an unlinked WhatsApp account gets no chat list,
        // no names, no previews and no unread counts. Only the QR screen on the
        // right can unlock this panel, and only after the phone scans it.
        if self.accounts[self.account].kind.is_whatsapp() && !self.wa_paired(self.account) {
            let body = Rect::from_min_max(
                Pos2::new(rect.min.x, header.max.y),
                rect.max,
            );
            ui.painter().rect_filled(body, 0.0, p.panel);
            let center = body.center();
            let shield = Rect::from_center_size(center - Vec2::new(0.0, 58.0), Vec2::new(34.0, 30.0));
            ui.painter().rect_filled(shield, CornerRadius::same(8), p.accent_soft);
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
                "Chats are locked",
                FontId::proportional(17.0 * self.font_scale),
                p.text,
            );
            ui.painter().text(
                center + Vec2::new(0.0, 34.0),
                Align2::CENTER_CENTER,
                "Scan the QR code to load your conversations.",
                FontId::proportional(12.5 * self.font_scale),
                p.secondary,
            );
            ui.painter().text(
                center + Vec2::new(0.0, 58.0),
                Align2::CENTER_CENTER,
                "Nothing from a previous session is shown here.",
                FontId::proportional(11.5 * self.font_scale),
                p.dim,
            );
            return;
        }

        let search_rect = Rect::from_min_max(
            Pos2::new(rect.min.x + 14.0, header.max.y + 10.0),
            Pos2::new(rect.max.x - 14.0, header.max.y + 48.0),
        );
        ui.painter().rect_filled(search_rect, CornerRadius::same(11), p.surface);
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
                .id(egui::Id::new("chat_search"))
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
                .interact(clear, ui.id().with("clear_search"), Sense::click())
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
        let filters = [Filter::All, Filter::Unread, Filter::Private, Filter::Favorites];
        let mut x = rect.min.x + 18.0;
        for f in filters {
            let label = f.label();
            let width = label.chars().count() as f32 * 6.8 * self.font_scale + 28.0;
            let r = Rect::from_min_max(
                Pos2::new(x, filter_y),
                Pos2::new(x + width, filter_y + 34.0),
            );
            let selected = self.filter == f;
            ui.painter().rect_filled(
                r,
                CornerRadius::same(17),
                if selected { p.accent_soft } else { p.surface },
            );
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(12.5 * self.font_scale),
                if selected { p.accent } else { p.secondary },
            );
            if ui
                .interact(r, ui.id().with(("filter", f.label())), Sense::click())
                .clicked()
            {
                self.filter = f;
            }
            x += width + 9.0;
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
                    let badge_room = if c.unread > 0 { 46.0 } else if c.favorite { 24.0 } else { 0.0 };
                    // WhatsApp shows the last outgoing message's ticks before its preview.
                    let list_status = c
                        .messages
                        .last()
                        .filter(|m| m.outgoing)
                        .map(|m| m.delivery);
                    let list_status_w = if list_status.is_some() {
                        17.0 * self.font_scale
                    } else {
                        0.0
                    };
                    let preview_x = tx + list_status_w;
                    let preview_raw = if self.hide_previews { "Message hidden" } else { &c.preview };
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
            let status_line = clipped_text(ui, &status, status_font.clone(), title_room);
            ui.painter().text(
                Pos2::new(header.min.x + 80.0, header.min.y + 66.0),
                Align2::LEFT_CENTER,
                &status_line,
                status_font,
                status_color,
            );
            if typing {
                let dots = ((now * 3.0) as usize % 3) + 1;
                let dot_text = ".".repeat(dots);
                ui.painter().text(
                    Pos2::new(header.min.x + 126.0, header.min.y + 66.0),
                    Align2::LEFT_CENTER,
                    dot_text,
                    FontId::proportional(14.0 * self.font_scale),
                    status_color,
                );
            }
            let icons = [header.max.x - 106.0, header.max.x - 60.0];
            icon_search(ui.painter(), Pos2::new(icons[0], header.center().y), p.secondary, 6.5);
            icon_menu(ui.painter(), Pos2::new(icons[1], header.center().y), p.secondary);
            for (i, x) in icons.iter().enumerate() {
                let r = Rect::from_center_size(Pos2::new(*x, header.center().y), Vec2::splat(40.0));
                if ui.interact(r, ui.id().with(("head_icon", i)), Sense::click()).clicked() {
                    if i == 0 {
                        ui.memory_mut(|m| m.request_focus(egui::Id::new("chat_search")));
                    } else {
                        self.chat_menu_open = true;
                    }
                }
            }
        }
        ui.painter().line_segment(
            [
                Pos2::new(rect.min.x, header.max.y),
                Pos2::new(rect.max.x, header.max.y),
            ],
            Stroke::new(1.0, p.border),
        );

        let composer_h = 100.0;
        let composer = Rect::from_min_max(
            Pos2::new(rect.min.x, rect.max.y - composer_h),
            rect.max,
        );
        ui.painter().rect_filled(composer, 0.0, p.chat);
        ui.painter().line_segment(
            [
                Pos2::new(rect.min.x, composer.min.y),
                Pos2::new(rect.max.x, composer.min.y),
            ],
            Stroke::new(1.0, p.border),
        );

        let chat_area = Rect::from_min_max(
            Pos2::new(rect.min.x, header.max.y),
            Pos2::new(rect.max.x, composer.min.y),
        );
        let mut area_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(chat_area)
                .layout(Layout::top_down(Align::Min)),
        );
        self.draw_messages(&mut area_ui, chat_area, p);

        self.draw_composer(ui, composer, p);
    }

    fn draw_messages(&mut self, ui: &mut Ui, rect: Rect, p: Palette) {
        let max_bw = (rect.width() * 0.62).clamp(200.0, 400.0);
        let font = FontId::proportional(14.0 * self.font_scale);
        let messages: Vec<Message> = self
            .chat()
            .map(|c| c.messages.clone())
            .unwrap_or_default();
        let name = self.chat.clone();
        ScrollArea::vertical()
            .id_salt(("messages", &name))
            .stick_to_bottom(true)
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.add_space(18.0);
                let now = ui.ctx().input(|i| i.time);
                for (i, msg) in messages.iter().enumerate() {
                    let detail = message_detail(msg);
                    // New rows ease upward into place; saved rows (born == 0)
                    // are already settled and draw normally.
                    let (progress, slide): (f32, f32) = if msg.born > 0.0 {
                        let t = ((now - msg.born).max(0.0) / 0.28).min(1.0) as f32;
                        (1.0 - (1.0 - t).powi(3), (1.0 - t) * 14.0)
                    } else {
                        (1.0, 0.0)
                    };
                    let alpha = 0.25 + 0.75 * progress;
                    let text_color = p.text.gamma_multiply(alpha);
                    // Leave room for the time and the delivery mark so the
                    // status never sits on top of the message text.
                    let time_font = FontId::proportional(10.5 * self.font_scale);
                    let status_w = if msg.outgoing {
                        status_width(msg.delivery, self.font_scale)
                    } else {
                        0.0
                    };
                    let reserve =
                        (text_width(ui, &msg.time, time_font.clone()) + status_w + 26.0)
                            .min(max_bw - 24.0);
                    let (galley, bw) = ui.fonts_mut(|fonts| {
                        let plain = fonts.layout_no_wrap(detail.body.clone(), font.clone(), text_color);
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
                    .gamma_multiply(0.45 + 0.55 * progress);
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
                    if msg.outgoing {
                        draw_status_mark(
                            &paint,
                            Pos2::new(
                                bubble.max.x - 10.0 - status_w * 0.5,
                                bubble.max.y - 18.0,
                            ),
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
        icon_plus(
            ui.painter(),
            Pos2::new(icon_x, cy),
            p.secondary,
        );
        if ui
            .interact(
                Rect::from_center_size(Pos2::new(icon_x, cy), Vec2::splat(42.0)),
                ui.id().with("attach"),
                Sense::click(),
            )
            .clicked()
        {
            self.attach_open = !self.attach_open;
        }
        let emoji_x = rect.min.x + 74.0;
        ui.painter().circle_stroke(
            Pos2::new(emoji_x, cy),
            8.0,
            Stroke::new(1.5, p.secondary),
        );
        ui.painter().circle_filled(Pos2::new(emoji_x - 3.0, cy - 2.0), 1.0, p.secondary);
        ui.painter().circle_filled(Pos2::new(emoji_x + 3.0, cy - 2.0), 1.0, p.secondary);
        if ui
            .interact(
                Rect::from_center_size(Pos2::new(emoji_x, cy), Vec2::splat(38.0)),
                ui.id().with("emoji"),
                Sense::click(),
            )
            .clicked()
        {
            self.draft.push_str(" :)");
        }

        let input = Rect::from_min_max(
            Pos2::new(rect.min.x + 96.0, cy - 24.0),
            Pos2::new(rect.max.x - 78.0, cy + 24.0),
        );
        ui.painter().rect_filled(input, CornerRadius::same(14), p.surface);
        let field = input.shrink2(Vec2::new(30.0, 2.0));
        let edit = TextEdit::singleline(&mut self.draft)
            .id(egui::Id::new("composer_text"))
            .hint_text("Type a message")
            .frame(Frame::NONE)
            .text_color(p.text);
        let response = ui.put(field, edit);
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        if enter && response.has_focus() && self.enter_sends {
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
                ui.id().with("send"),
                Sense::click(),
            )
            .clicked()
        {
            self.send(None, None, ui.ctx());
        }
        ui.painter().text(
            Pos2::new(rect.min.x + 96.0, rect.min.y + 80.0),
            Align2::LEFT_CENTER,
            "Enter sends  ·  Shift+Enter for a new line  ·  Ctrl+V pastes a picture",
            FontId::proportional(10.5 * self.font_scale),
            p.dim,
        );

        if let Some(idx) = self.focused_message {
            let bar = Rect::from_min_max(
                Pos2::new(rect.min.x + 12.0, rect.min.y - 46.0),
                Pos2::new(rect.min.x + 540.0, rect.min.y - 8.0),
            );
            ui.painter().rect_filled(bar, CornerRadius::same(12), p.surface_hover);
            for (i, label) in ["Reply", "React", "Copy", "Forward", "Delete"]
                .iter()
                .enumerate()
            {
                let r = Rect::from_min_max(
                    Pos2::new(bar.min.x + 8.0 + i as f32 * 78.0, bar.min.y + 5.0),
                    Pos2::new(bar.min.x + 82.0 + i as f32 * 78.0, bar.max.y - 5.0),
                );
                if ui
                    .interact(r, ui.id().with(("msg_action", i)), Sense::click())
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
        let Some(idx) = self.focused_message else { return };
        let Some(chat) = self.chat_mut() else { return };
        if idx >= chat.messages.len() {
            self.focused_message = None;
            return;
        }
        match action {
            0 => {
                let text = chat.messages[idx].text.clone();
                self.draft = format!("> {}\n", text.chars().take(48).collect::<String>());
                ctx.memory_mut(|m| m.request_focus(egui::Id::new("composer_text")));
            }
            1 => {
                let reaction = if chat.messages[idx].reaction.is_some() {
                    None
                } else {
                    Some("♥".to_owned())
                };
                chat.messages[idx].reaction = reaction;
            }
            2 => {
                ctx.copy_text(chat.messages[idx].text.clone());
                self.notify("Copied to clipboard".to_owned(), ctx);
            }
            3 => {
                let msg = chat.messages[idx].clone();
                let next = (self.account + 1) % self.accounts.len();
                self.account = next;
                self.chat = self.accounts[next].chats.first().map(|c| c.name.clone()).unwrap_or_default();
                let target = self.chat.clone();
                if let Some(c) = self.chat_mut() {
                    c.messages.push(msg);
                }
                self.notify(format!("Forwarded to {target}"), ctx);
            }
            _ => {
                chat.messages.remove(idx);
                self.notify("Message deleted".to_owned(), ctx);
            }
        }
        self.persist();
        self.focused_message = None;
    }

    fn draw_popups(&mut self, ctx: &Context) {
        let p = self.p();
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
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(226.0, 48.0), Sense::click());
                        if i == self.account {
                            ui.painter().rect_filled(r, CornerRadius::same(9), p.surface_hover);
                        }
                        chip_avatar(ui.painter(), r.left_center() + Vec2::new(24.0, 0.0), 14.0, avatar, p.accent, &initials, self.font_scale);
                        ui.painter().text(r.left_center() + Vec2::new(48.0, -8.0), Align2::LEFT_CENTER, &name, FontId::proportional(13.5 * self.font_scale), p.text);
                        ui.painter().text(r.left_center() + Vec2::new(48.0, 10.0), Align2::LEFT_CENTER, service, FontId::proportional(11.0 * self.font_scale), p.dim);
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
                    let (add_rect, add_resp) = ui.allocate_exact_size(
                        Vec2::new(226.0, 38.0),
                        Sense::click(),
                    );
                    ui.painter().rect_filled(add_rect, CornerRadius::same(9), p.surface);
                    ui.painter().text(
                        add_rect.center(),
                        Align2::CENTER_CENTER,
                        "+  Add account",
                        FontId::proportional(13.0 * self.font_scale),
                        p.accent,
                    );
                    if add_resp.clicked() {
                        close_requested = true;
                        self.settings_page = SettingsPage::Accounts;
                        self.settings_open = true;
                        ctx.memory_mut(|m| m.request_focus(egui::Id::new("new_account_name")));
                    }
                    ui.add_space(6.0);
                    let (manage_rect, manage_resp) = ui.allocate_exact_size(
                        Vec2::new(226.0, 34.0),
                        Sense::click(),
                    );
                    ui.painter().rect_filled(manage_rect, CornerRadius::same(9), p.surface);
                    ui.painter().text(
                        manage_rect.center(),
                        Align2::CENTER_CENTER,
                        "Manage all accounts",
                        FontId::proportional(12.5 * self.font_scale),
                        p.text,
                    );
                    if manage_resp.clicked() {
                        close_requested = true;
                        self.settings_page = SettingsPage::Accounts;
                        self.settings_open = true;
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
                        && i.pointer.interact_pos().map_or(true, |pos| {
                            menu_rect.map_or(true, |rect| !rect.contains(pos))
                        })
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
                        self.settings_page = SettingsPage::Accounts;
                        self.settings_open = true;
                        ctx.memory_mut(|m| m.request_focus(egui::Id::new("new_account_name")));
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
                                ui.label("Scan the QR code in the main window first.");
                                ui.small("No conversations are loaded before a successful scan.");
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
            Window::new("Chat")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .title_bar(false)
                .anchor(Align2::RIGHT_TOP, Vec2::new(-14.0, 110.0))
                .fixed_size([210.0, 152.0])
                .show(ctx, |ui| {
                    if ui.button("Mark as unread").clicked() {
                        if let Some(c) = self.chat_mut() {
                            c.unread = 1;
                        }
                        self.persist();
                        self.chat_menu_open = false;
                    }
                    if ui.button("Clear chat").clicked() {
                        if let Some(c) = self.chat_mut() {
                            c.messages.clear();
                        }
                        self.persist();
                        self.chat_menu_open = false;
                    }
                    if ui.button("Copy history").clicked() {
                        if let Some(c) = self.chat() {
                            let text = c.messages.iter().map(|m| format!("{}: {}", if m.outgoing {"You"} else {&c.name}, m.text)).collect::<Vec<_>>().join("\n");
                            ctx.copy_text(text);
                        }
                        self.chat_menu_open = false;
                    }
                });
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
        chip_avatar(ui.painter(), center + Vec2::new(0.0, -96.0), 30.0, avatar, p.accent, &initials, self.font_scale);
        ui.painter().text(center + Vec2::new(0.0,-46.0), Align2::CENTER_CENTER, service, FontId::proportional(26.0*self.font_scale), p.accent);
        ui.painter().text(center + Vec2::new(0.0,-12.0), Align2::CENTER_CENTER, &self.accounts[ai].name, FontId::proportional(16.0*self.font_scale), p.text);
        ui.painter().text(center + Vec2::new(0.0,20.0), Align2::CENTER_CENTER, "Messages stay in this service's own window.", FontId::proportional(13.0*self.font_scale), p.secondary);
        ui.painter().text(center + Vec2::new(0.0,44.0), Align2::CENTER_CENTER, &url, FontId::proportional(11.0*self.font_scale), p.dim);
        let button_label = format!("Open {}", service);
        let button_w = (button_label.chars().count() as f32 * 8.0 + 64.0).max(220.0);
        let btn = Rect::from_center_size(center + Vec2::new(0.0,94.0), Vec2::new(button_w,44.0));
        let resp = ui.interact(btn, ui.id().with(("open_service",ai)), Sense::click());
        let fill = if resp.hovered() { p.accent_soft } else { p.surface_hover };
        ui.painter().rect_filled(btn, CornerRadius::same(12), fill);
        ui.painter().text(btn.center(), Align2::CENTER_CENTER, &button_label, FontId::proportional(14.0*self.font_scale), p.text);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            self.open_external_window(ai, ui.ctx());
        }
        let hint = Rect::from_center_size(center + Vec2::new(0.0,140.0), Vec2::new(400.0,24.0));
        ui.painter().text(hint.center(), Align2::CENTER_CENTER, "Add more services from Accounts settings.", FontId::proportional(11.0*self.font_scale), p.dim);
    }

    fn open_external_window(&mut self, ai: usize, ctx: &Context) {
        let url = self.accounts[ai].service_id.clone();
        let name = self.accounts[ai].name.clone();
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("open").arg(&url).spawn();
        #[cfg(target_os = "windows")]
        let _ = std::process::Command::new("cmd").args(["/C","start","", &url]).spawn();
        #[cfg(all(not(target_os="macos"), not(target_os="windows")))]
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
        Window::new("Settings")
            .open(&mut open)
            .default_size([680.0, 500.0])
            .min_size([520.0, 400.0])
            .resizable(true)
            .vscroll(true)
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
                        Vec2::new(170.0, ui.available_height()),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.painter().rect_filled(
                                ui.available_rect_before_wrap(),
                                0.0,
                                p.panel,
                            );
                            for page in pages {
                                let (r, resp) =
                                    ui.allocate_exact_size(Vec2::new(162.0, 42.0), Sense::click());
                                if self.settings_page == page {
                                    ui.painter()
                                        .rect_filled(r, CornerRadius::same(10), p.surface_hover);
                                }
                                ui.painter().text(
                                    r.left_center() + Vec2::new(14.0, 0.0),
                                    Align2::LEFT_CENTER,
                                    page.label(),
                                    FontId::proportional(13.5 * self.font_scale),
                                    if self.settings_page == page {
                                        p.accent
                                    } else {
                                        p.text
                                    },
                                );
                                if resp.clicked() {
                                    self.settings_page = page;
                                }
                            }
                        },
                    );
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.heading(self.settings_page.label());
                        ui.add_space(8.0);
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
                                ui.small("WhatsApp accounts require a fresh QR scan each launch; no saved chats are loaded before it.");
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
                                            wa.paired = false; wa.qr = None; wa.qr_texture = None;
                                            wa.status = "Preparing a fresh link code…".to_owned();
                                        }
                                        self.accounts[i].chats.clear();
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
                                    self.chat = self.accounts.get(self.account).and_then(|a| a.chats.first()).map(|c| c.name.clone()).unwrap_or_default();
                                    self.persist();
                                }
                                if let Some(i) = remove_idx {
                                    self.accounts.remove(i);
                                    if i < self.wa_accounts.len() { self.wa_accounts.remove(i); }
                                    if self.rename_account == Some(i) { self.rename_account = None; }
                                    if self.adding_whatsapp == Some(i) { self.adding_whatsapp = None; }
                                    if self.account >= self.accounts.len() { self.account = self.accounts.len().saturating_sub(1); }
                                    self.chat = self.accounts.get(self.account).and_then(|a| a.chats.first()).map(|c| c.name.clone()).unwrap_or_default();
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
                                            .id(egui::Id::new("new_account_name"))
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
                            }
                            SettingsPage::Privacy => {
                                ui.checkbox(&mut self.app_lock, "Lock the window");
                                if self.app_lock && ui.button("Lock now").clicked() {
                                    self.locked = true;
                                }
                                ui.label("Unlock code: 1234");
                                ui.separator();
                                ui.label("Every launch needs a fresh QR scan.");
                                ui.small("Saved chats and device links are cleared at startup, so nothing is loaded before you scan.");
                            }
                            SettingsPage::Notifications => {
                                ui.checkbox(&mut self.notifications, "Show in-app notifications");
                                ui.checkbox(&mut self.sound, "Play sounds for new messages");
                                ui.label("Desktop system notifications need an OS integration.");
                            }
                            SettingsPage::Advanced => {
                                ui.label("This is a native WhatsApp companion: it talks to your phone through the WhatsApp Web protocol, with no browser engine.");
                                ui.label("Text messages are supported. Media, calls and reactions are not implemented in this build.");
                                if ui.button("Copy all chat histories").clicked() {
                                    let mut all = String::new();
                                    for account in &self.accounts {
                                        for c in &account.chats {
                                            for m in &c.messages {
                                                all.push_str(&format!("{} / {}: {}\n", account.name, c.name, m.text));
                                            }
                                        }
                                    }
                                    ctx.copy_text(all);
                                }
                            }
                        }
                    });
                });
            });
        self.settings_open = open;
    }

    fn draw_lock(&mut self, ui: &mut Ui) {
        let p = self.p();
        {
                let r = ui.available_rect_before_wrap();
                ui.painter().rect_filled(r, 0.0, p.window);
                let card = Rect::from_center_size(r.center(), Vec2::new(340.0, 220.0));
                ui.painter().rect_filled(card, CornerRadius::same(16), p.panel);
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
        let Some((text, at)) = self.toast.clone() else { return };
        let now = ctx.input(|i| i.time);
        if now - at > 2.6 {
            self.toast = None;
            return;
        }
        egui::Area::new(egui::Id::new("toast"))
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

/// Horizontal room beside the timestamp for an outgoing message's status.
fn status_width(delivery: Delivery, scale: f32) -> f32 {
    match delivery {
        Delivery::Pending => 18.0 * scale,
        Delivery::Sent => 13.0 * scale,
        Delivery::Delivered | Delivery::Read => 22.0 * scale,
        Delivery::Failed => 14.0 * scale,
    }
}

fn draw_check(
    painter: &egui::Painter,
    center: Pos2,
    offset: f32,
    color: Color32,
    scale: f32,
) {
    let stroke = Stroke::new(1.6 * scale, color);
    painter.line_segment(
        [
            center + Vec2::new(offset - 4.0 * scale, 0.4 * scale),
            center + Vec2::new(offset - 1.0 * scale, 3.2 * scale),
        ],
        stroke,
    );
    painter.line_segment(
        [
            center + Vec2::new(offset - 1.0 * scale, 3.2 * scale),
            center + Vec2::new(offset + 4.4 * scale, -3.4 * scale),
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
            painter.circle_stroke(center, 5.0 * scale, Stroke::new(1.4 * scale, color));
            let stroke = Stroke::new(1.4 * scale, color);
            painter.line_segment([center, center + Vec2::new(0.0, -3.0 * scale)], stroke);
            painter.line_segment(
                [center, center + Vec2::new(2.7 * scale, 1.4 * scale)],
                stroke,
            );
        }
        Delivery::Sent => draw_check(painter, center, 0.0, color, scale),
        Delivery::Delivered | Delivery::Read => {
            draw_check(painter, center, -3.2 * scale, color, scale);
            draw_check(painter, center, 3.2 * scale, color, scale);
        }
        Delivery::Failed => {
            painter.circle_stroke(center, 5.5 * scale, Stroke::new(1.4 * scale, color));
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



fn chrono_like_time() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() % 86400)
        .unwrap_or(0);
    let hour = secs / 3600;
    let min = (secs % 3600) / 60;
    let suffix = if hour >= 12 { "PM" } else { "AM" };
    let h12 = if hour % 12 == 0 { 12 } else { hour % 12 };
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
            let mid = (low + high + 1) / 2;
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
    painter.circle_filled(center, r, fill);
    painter.text(
        center,
        Align2::CENTER_CENTER,
        initials,
        FontId::proportional(11.0 * scale.min(1.1)),
        Color32::from_rgb(0xf2, 0xf6, 0xf7),
    );
    painter.circle_filled(
        center + Vec2::new(r * 0.72, r * 0.72),
        4.0,
        badge,
    );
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

fn icon_search(painter: &egui::Painter, c: Pos2, color: Color32, r: f32) {
    painter.circle_stroke(c, r, Stroke::new(1.4, color));
    painter.line_segment(
        [c + Vec2::new(r * 0.7, r * 0.7), c + Vec2::new(r * 1.5, r * 1.5)],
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
