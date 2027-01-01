#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeChoice {
    #[default]
    Device,
    Light,
    Dark,
}

impl ThemeChoice {
    const ALL: [Self; 3] = [Self::Device, Self::Light, Self::Dark];

    fn stored(self) -> &'static str {
        match self {
            Self::Device => "device",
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Setting {
    Theme(ThemeChoice),
}

impl Setting {
    pub fn key(&self) -> &'static str {
        match self {
            Self::Theme(_) => THEME_KEY,
        }
    }

    pub fn value(&self) -> &str {
        match self {
            Self::Theme(choice) => choice.stored(),
        }
    }

    pub fn from_stored(key: &str, value: &str) -> Option<Self> {
        match key {
            THEME_KEY => ThemeChoice::from_stored(value).map(Self::Theme),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Settings {
    pub theme: ThemeChoice,
}

impl Settings {
    pub fn apply(&mut self, setting: &Setting) {
        match setting {
            Setting::Theme(choice) => self.theme = *choice,
        }
    }
}

#[derive(Debug, Default)]
pub struct TrackedSettings {
    current: Settings,
    unsaved: Vec<Setting>,
}

impl TrackedSettings {
    pub fn current(&self) -> &Settings {
        &self.current
    }

    pub fn change(&mut self, setting: Setting) {
        self.current.apply(&setting);
        self.unsaved.retain(|other| other.key() != setting.key());
        self.unsaved.push(setting);
    }

    pub fn finish_loading(&mut self, loaded: Settings) {
        self.current = loaded;
        for setting in &self.unsaved {
            self.current.apply(setting);
        }
    }

    pub fn take_unsaved(&mut self) -> Vec<Setting> {
        std::mem::take(&mut self.unsaved)
    }

    pub fn restore_unsaved(&mut self, failed: Vec<Setting>) {
        for setting in failed {
            if self
                .unsaved
                .iter()
                .all(|newer| newer.key() != setting.key())
            {
                self.unsaved.push(setting);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(choice: ThemeChoice) -> Setting {
        Setting::Theme(choice)
    }

    #[test]
    fn every_theme_choice_survives_storage() {
        for choice in ThemeChoice::ALL {
            let setting = theme(choice);
            assert_eq!(
                Setting::from_stored(setting.key(), setting.value()),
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

    #[test]
    fn a_failed_save_is_kept_unless_the_setting_changed_again() {
        let mut settings = TrackedSettings::default();
        settings.change(theme(ThemeChoice::Light));
        let failed = settings.take_unsaved();
        settings.restore_unsaved(failed.clone());
        assert_eq!(settings.take_unsaved(), failed);

        settings.change(theme(ThemeChoice::Dark));
        settings.restore_unsaved(failed);
        assert_eq!(settings.take_unsaved(), vec![theme(ThemeChoice::Dark)]);
    }
}
