use crate::theme::ThemeChoice;
use std::{fs, path::PathBuf};

/// The small set of choices that should survive a restart. Chat content and
/// companion links are deliberately stored separately from these preferences.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Prefs {
    pub theme: ThemeChoice,
    pub font_scale: f32,
    pub cozy: bool,
    pub wallpaper: bool,
    pub enter_sends: bool,
    pub hide_previews: bool,
    pub notifications: bool,
    pub sound: bool,
    pub app_lock: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::Amoled,
            font_scale: 1.06,
            cozy: true,
            wallpaper: true,
            enter_sends: true,
            hide_previews: false,
            notifications: true,
            sound: true,
            app_lock: false,
        }
    }
}

fn file_path() -> PathBuf {
    crate::state::data_dir().join("preferences.txt")
}

fn parse(text: &str) -> Prefs {
    let mut prefs = Prefs::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "theme" => prefs.theme = ThemeChoice::from_code(value.parse().unwrap_or(0)),
            "font_scale" => {
                if let Ok(scale) = value.parse::<f32>() {
                    if scale.is_finite() {
                        prefs.font_scale = scale.clamp(0.9, 1.4);
                    }
                }
            }
            "cozy" => prefs.cozy = parse_flag(value, prefs.cozy),
            "wallpaper" => prefs.wallpaper = parse_flag(value, prefs.wallpaper),
            "enter_sends" => prefs.enter_sends = parse_flag(value, prefs.enter_sends),
            "hide_previews" => prefs.hide_previews = parse_flag(value, prefs.hide_previews),
            "notifications" => prefs.notifications = parse_flag(value, prefs.notifications),
            "sound" => prefs.sound = parse_flag(value, prefs.sound),
            "app_lock" => prefs.app_lock = parse_flag(value, prefs.app_lock),
            _ => {}
        }
    }
    prefs
}

impl Prefs {
    pub fn load() -> Self {
        fs::read_to_string(file_path())
            .ok()
            .map(|text| parse(&text))
            .unwrap_or_default()
    }

    fn serialize(&self) -> String {
        format!(
            "theme={}\nfont_scale={:.3}\ncozy={}\nwallpaper={}\nenter_sends={}\nhide_previews={}\nnotifications={}\nsound={}\napp_lock={}\n",
            self.theme.code(),
            self.font_scale,
            flag(self.cozy),
            flag(self.wallpaper),
            flag(self.enter_sends),
            flag(self.hide_previews),
            flag(self.notifications),
            flag(self.sound),
            flag(self.app_lock),
        )
    }

    pub fn save(self) {
        let text = self.serialize();
        let path = file_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, text);
    }
}

fn flag(value: bool) -> u8 {
    u8::from(value)
}

/// An unreadable flag leaves the previous (usually default) value in place.
fn parse_flag(value: &str, previous: bool) -> bool {
    match value {
        "0" => false,
        "1" => true,
        _ => previous,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_survive_a_round_trip() {
        let prefs = Prefs {
            theme: ThemeChoice::Slate,
            font_scale: 1.25,
            cozy: false,
            wallpaper: false,
            enter_sends: false,
            hide_previews: true,
            notifications: true,
            sound: false,
            app_lock: true,
        };
        let text = prefs.serialize();
        assert_eq!(parse(&text), prefs);
    }

    #[test]
    fn missing_and_out_of_range_preferences_fall_back_safely() {
        let prefs = parse("theme=99\nfont_scale=99\ncozy=maybe\nwallpaper=1\n");
        assert_eq!(prefs.theme, ThemeChoice::Amoled);
        assert_eq!(prefs.font_scale, 1.4);
        assert!(prefs.cozy);
        assert!(prefs.wallpaper);
    }
}
