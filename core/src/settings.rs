use crate::shortcuts::{Key, Shortcut, ShortcutChange, Shortcuts};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    fn stored(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    fn from_stored(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|choice| choice.stored() == value)
    }
}

const THEME_KEY: &str = "theme";

const NO_KEY: &str = "none";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Setting {
    Theme(ThemeChoice),
    Shortcut(ShortcutChange),
}

impl Setting {
    pub fn key(&self) -> &'static str {
        match self {
            Self::Theme(_) => THEME_KEY,
            Self::Shortcut(change) => change.shortcut.stored_name(),
        }
    }

    pub fn value(&self) -> Option<String> {
        match self {
            Self::Theme(choice) => Some(choice.stored().to_string()),
            Self::Shortcut(change) if change.is_default() => None,
            Self::Shortcut(change) => Some(
                change
                    .key
                    .as_ref()
                    .map_or_else(|| NO_KEY.to_string(), Key::to_string),
            ),
        }
    }

    pub fn from_stored(key: &str, value: &str) -> Option<Self> {
        if key == THEME_KEY {
            return ThemeChoice::from_stored(value).map(Self::Theme);
        }
        let shortcut = Shortcut::ALL
            .iter()
            .copied()
            .find(|shortcut| shortcut.stored_name() == key)?;
        let key = match value {
            NO_KEY => None,
            text => Some(Key::parse(text)?),
        };
        Some(Self::Shortcut(ShortcutChange { shortcut, key }))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Settings {
    pub theme: ThemeChoice,
    pub shortcuts: Shortcuts,
}

impl Settings {
    pub fn from_saved(saved: impl IntoIterator<Item = Setting>) -> Self {
        let mut theme = ThemeChoice::default();
        let mut shortcuts = Vec::new();
        for setting in saved {
            match setting {
                Setting::Theme(choice) => theme = choice,
                Setting::Shortcut(change) => shortcuts.push(change),
            }
        }
        Self {
            theme,
            shortcuts: Shortcuts::from_saved(shortcuts),
        }
    }

    fn apply(&mut self, setting: Setting) -> Vec<Setting> {
        match setting {
            Setting::Theme(choice) => {
                self.theme = choice;
                vec![setting]
            }
            Setting::Shortcut(change) => shortcut_settings(self.shortcuts.apply(change)),
        }
    }
}

fn shortcut_settings(changes: Vec<ShortcutChange>) -> Vec<Setting> {
    changes.into_iter().map(Setting::Shortcut).collect()
}

#[derive(Debug, Clone)]
enum Request {
    Change(Setting),
    ResetShortcuts,
}

#[derive(Debug, Default)]
pub struct TrackedSettings {
    current: Settings,
    unsaved: Vec<Setting>,
    requested_since_last_save: Vec<Request>,
}

impl TrackedSettings {
    pub fn current(&self) -> &Settings {
        &self.current
    }

    pub fn change(&mut self, setting: Setting) {
        self.perform(Request::Change(setting));
    }

    pub fn reset_shortcuts(&mut self) {
        self.perform(Request::ResetShortcuts);
    }

    pub fn finish_loading(&mut self, loaded: Settings) {
        self.current = loaded;
        self.unsaved.clear();
        for request in std::mem::take(&mut self.requested_since_last_save) {
            self.perform(request);
        }
    }

    pub fn has_unsaved(&self) -> bool {
        !self.unsaved.is_empty()
    }

    pub fn take_unsaved(&mut self) -> Vec<Setting> {
        self.requested_since_last_save.clear();
        std::mem::take(&mut self.unsaved)
    }

    pub fn save_failed(&mut self, failed: Vec<Setting>) {
        self.unsaved = with_newer(failed, std::mem::take(&mut self.unsaved));
    }

    fn perform(&mut self, request: Request) {
        self.requested_since_last_save.push(request.clone());
        let to_save = match request {
            Request::Change(setting) => self.current.apply(setting),
            Request::ResetShortcuts => shortcut_settings(self.current.shortcuts.reset_all()),
        };
        self.unsaved = with_newer(std::mem::take(&mut self.unsaved), to_save);
    }
}

pub fn with_newer(mut settings: Vec<Setting>, newer: Vec<Setting>) -> Vec<Setting> {
    for setting in newer {
        settings.retain(|other| other.key() != setting.key());
        settings.push(setting);
    }
    settings
}

pub fn neighbour<T: Copy + PartialEq>(choices: &[T], current: T, forward: bool) -> Option<T> {
    let position = choices.iter().position(|choice| *choice == current)?;
    let next = if forward {
        position.checked_add(1)?
    } else {
        position.checked_sub(1)?
    };
    choices.get(next).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stepping_stops_at_both_ends() {
        let choices = ['a', 'b', 'c'];
        assert_eq!(neighbour(&choices, 'a', true), Some('b'));
        assert_eq!(neighbour(&choices, 'b', false), Some('a'));
        assert_eq!(neighbour(&choices, 'a', false), None);
        assert_eq!(neighbour(&choices, 'c', true), None);
    }

    fn theme(choice: ThemeChoice) -> Setting {
        Setting::Theme(choice)
    }

    #[test]
    fn every_theme_choice_survives_storage() {
        for choice in ThemeChoice::ALL {
            let setting = theme(choice);
            assert_eq!(
                setting
                    .value()
                    .and_then(|value| Setting::from_stored(setting.key(), &value)),
                Some(setting)
            );
        }
    }

    #[test]
    fn unknown_keys_and_invalid_values_are_not_settings() {
        assert_eq!(Setting::from_stored("from-the-future", "dark"), None);
        assert_eq!(Setting::from_stored(THEME_KEY, "purple"), None);
        assert_eq!(Setting::from_stored(THEME_KEY, ""), None);
    }

    #[test]
    fn a_change_made_while_loading_wins_over_the_loaded_value() {
        let mut settings = TrackedSettings::default();
        settings.change(theme(ThemeChoice::Light));
        settings.finish_loading(Settings {
            theme: ThemeChoice::Dark,
            ..Settings::default()
        });
        assert_eq!(settings.current().theme, ThemeChoice::Light);
        assert_eq!(settings.take_unsaved(), vec![theme(ThemeChoice::Light)]);
    }

    #[test]
    fn only_the_last_change_to_a_setting_is_saved() {
        let mut settings = TrackedSettings::default();
        settings.change(theme(ThemeChoice::Light));
        settings.change(theme(ThemeChoice::Dark));
        assert_eq!(settings.take_unsaved(), vec![theme(ThemeChoice::Dark)]);
        assert!(settings.take_unsaved().is_empty());
    }

    fn shortcut(shortcut: Shortcut, text: Option<&str>) -> Setting {
        Setting::Shortcut(ShortcutChange {
            shortcut,
            key: text.map(|text| Key::parse(text).expect("key")),
        })
    }

    fn held(settings: &TrackedSettings, shortcut: Shortcut) -> Option<String> {
        settings
            .current()
            .shortcuts
            .key(shortcut)
            .map(Key::to_string)
    }

    #[test]
    fn shortcuts_survive_storage_and_defaults_have_no_value() {
        for text in [Some("secondary-k"), None] {
            let setting = shortcut(Shortcut::MarkKeep, text);
            let value = setting.value().expect("stored value");
            assert_eq!(Setting::from_stored(setting.key(), &value), Some(setting));
        }
        assert_eq!(shortcut(Shortcut::MarkKeep, Some("p")).value(), None);
        assert_eq!(Setting::from_stored("shortcut.keep", "banana"), None);
        assert_eq!(Setting::from_stored("shortcut.unknown", "k"), None);
    }

    #[test]
    fn a_shortcut_changed_while_loading_wins_over_the_loaded_ones() {
        let mut settings = TrackedSettings::default();
        settings.change(shortcut(Shortcut::MarkReject, Some("k")));
        settings.finish_loading(Settings::from_saved([
            theme(ThemeChoice::Dark),
            shortcut(Shortcut::MarkKeep, Some("k")),
        ]));
        assert_eq!(held(&settings, Shortcut::MarkReject).as_deref(), Some("k"));
        assert_eq!(held(&settings, Shortcut::MarkKeep), None);
        assert_eq!(settings.current().theme, ThemeChoice::Dark);
        let restarted = Settings::from_saved(settings.take_unsaved());
        assert_eq!(restarted.shortcuts, settings.current().shortcuts);
    }

    #[test]
    fn a_key_displaced_only_before_loading_keeps_its_saved_key() {
        let mut settings = TrackedSettings::default();
        settings.change(shortcut(Shortcut::MarkKeep, Some("x")));
        assert_eq!(held(&settings, Shortcut::MarkReject), None);
        settings.finish_loading(Settings::from_saved([shortcut(
            Shortcut::MarkReject,
            Some("j"),
        )]));
        assert_eq!(held(&settings, Shortcut::MarkKeep).as_deref(), Some("x"));
        assert_eq!(held(&settings, Shortcut::MarkReject).as_deref(), Some("j"));
        assert_eq!(
            settings.take_unsaved(),
            vec![shortcut(Shortcut::MarkKeep, Some("x"))]
        );
    }

    #[test]
    fn a_failed_save_is_queued_again_without_undoing_newer_changes() {
        let mut settings = TrackedSettings::default();
        settings.change(theme(ThemeChoice::Light));
        settings.change(shortcut(Shortcut::MarkKeep, Some("k")));
        let failed = settings.take_unsaved();
        settings.change(theme(ThemeChoice::Dark));
        settings.save_failed(failed);
        assert_eq!(
            settings.take_unsaved(),
            vec![
                shortcut(Shortcut::MarkKeep, Some("k")),
                theme(ThemeChoice::Dark)
            ]
        );
        assert!(!settings.has_unsaved());
    }

    #[test]
    fn a_reset_made_while_loading_removes_the_loaded_shortcuts() {
        let mut settings = TrackedSettings::default();
        settings.reset_shortcuts();
        settings.finish_loading(Settings::from_saved([
            shortcut(Shortcut::MarkKeep, Some("x")),
            shortcut(Shortcut::MarkReject, None),
        ]));
        assert_eq!(settings.current().shortcuts, Shortcuts::default());
        let unsaved = settings.take_unsaved();
        assert_eq!(unsaved.len(), Shortcut::ALL.len());
        assert!(unsaved.iter().all(|setting| setting.value().is_none()));
    }

    #[test]
    fn a_reset_replaces_an_earlier_unsaved_change() {
        let mut settings = TrackedSettings::default();
        settings.change(shortcut(Shortcut::MarkKeep, Some("k")));
        settings.change(shortcut(Shortcut::MarkKeep, Some("p")));
        assert_eq!(
            settings.take_unsaved(),
            vec![shortcut(Shortcut::MarkKeep, Some("p"))]
        );
    }
}
