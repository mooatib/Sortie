use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPlatform {
    Mac,
    Other,
}

impl KeyPlatform {
    pub const HOST: Self = if cfg!(target_os = "macos") {
        Self::Mac
    } else {
        Self::Other
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyModifiers {
    pub secondary: bool,
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    pub system: bool,
    pub function: bool,
}

impl KeyModifiers {
    fn add(&mut self, word: &str, platform: KeyPlatform) -> bool {
        let flag = match (word, platform) {
            ("secondary", _) => &mut self.secondary,
            ("ctrl", KeyPlatform::Mac) => &mut self.control,
            ("super", KeyPlatform::Other) => &mut self.system,
            ("alt", _) => &mut self.alt,
            ("shift", _) => &mut self.shift,
            ("fn", _) => &mut self.function,
            _ => return false,
        };
        *flag = true;
        true
    }
}

const NAMED_KEYS: &[&str] = &[
    "enter",
    "tab",
    "space",
    "escape",
    "backspace",
    "delete",
    "insert",
    "up",
    "down",
    "left",
    "right",
    "home",
    "end",
    "pageup",
    "pagedown",
    "back",
    "forward",
    "cut",
    "copy",
    "paste",
    "new",
    "open",
    "save",
    "menu",
];

const LAST_FUNCTION_KEY: u8 = 35;

fn is_named_key(name: &str) -> bool {
    NAMED_KEYS.contains(&name)
        || (1..=LAST_FUNCTION_KEY).any(|number| name.strip_prefix('f') == Some(&number.to_string()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    modifiers: KeyModifiers,
    name: String,
}

impl Key {
    pub fn new(mut modifiers: KeyModifiers, name: &str) -> Option<Self> {
        let mut characters = name.chars();
        match (characters.next(), characters.next()) {
            (Some(single), None) if single.is_whitespace() || single.is_control() => return None,
            (Some(single), None) => modifiers.shift |= single.is_ascii_uppercase(),
            _ if is_named_key(name) => {}
            _ => return None,
        }
        Some(Self {
            modifiers,
            name: name.to_ascii_lowercase(),
        })
    }

    pub fn parse(source: &str) -> Option<Self> {
        Self::parse_on(source, KeyPlatform::HOST)
    }

    pub fn parse_on(source: &str, platform: KeyPlatform) -> Option<Self> {
        let mut modifiers = KeyModifiers::default();
        let mut rest = source;
        while let Some((word, tail)) = rest.split_once('-') {
            if tail.is_empty() || !modifiers.add(word, platform) {
                break;
            }
            rest = tail;
        }
        Self::new(modifiers, rest)
    }

    pub fn modifiers(&self) -> KeyModifiers {
        self.modifiers
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn types_text(&self) -> bool {
        self.types_text_on(KeyPlatform::HOST)
    }

    pub fn types_text_on(&self, platform: KeyPlatform) -> bool {
        let KeyModifiers {
            secondary,
            control,
            alt,
            system,
            ..
        } = self.modifiers;
        let printable = self.name == "space" || self.name.chars().count() == 1;
        printable
            && match platform {
                KeyPlatform::Mac => !secondary && !control,
                KeyPlatform::Other => !system && secondary == alt,
            }
    }
}

impl fmt::Display for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let modifiers = self.modifiers;
        for (held, word) in [
            (modifiers.secondary, "secondary-"),
            (modifiers.control, "ctrl-"),
            (modifiers.alt, "alt-"),
            (modifiers.shift, "shift-"),
            (modifiers.system, "super-"),
            (modifiers.function, "fn-"),
        ] {
            if held {
                formatter.write_str(word)?;
            }
        }
        formatter.write_str(&self.name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    MainWindow,
    TagBox,
    EmptyTagBox,
    FolderMenu,
    Process,
    ShortcutHelp,
    Settings,
}

impl Place {
    pub const ALL: [Self; 7] = [
        Self::MainWindow,
        Self::TagBox,
        Self::EmptyTagBox,
        Self::FolderMenu,
        Self::Process,
        Self::ShortcutHelp,
        Self::Settings,
    ];

    fn accepts_text(self) -> bool {
        matches!(self, Self::TagBox | Self::EmptyTagBox)
    }
}

const MAIN: &[Place] = &[Place::MainWindow];
const PROCESS: &[Place] = &[Place::Process];
const TAG_BOX: &[Place] = &[Place::TagBox, Place::EmptyTagBox];
const FOLDER_MENU: &[Place] = &[Place::FolderMenu];
const SETTINGS: &[Place] = &[Place::Settings];

macro_rules! shortcut_table {
    ($($action:ident, $stored_name:literal, $default_key:literal, $places:expr;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Shortcut {
            $($action,)+
        }

        impl Shortcut {
            pub const ALL: &'static [Self] = &[$(Self::$action,)+];

            pub fn stored_name(self) -> &'static str {
                match self {
                    $(Self::$action => concat!("shortcut.", $stored_name),)+
                }
            }

            fn default_text(self) -> &'static str {
                match self {
                    $(Self::$action => $default_key,)+
                }
            }

            pub fn places(self) -> &'static [Place] {
                match self {
                    $(Self::$action => $places,)+
                }
            }
        }
    };
}

shortcut_table! {
    SelectUp, "select-up", "up", MAIN;
    SelectDown, "select-down", "down", MAIN;
    SelectPrevious, "select-previous", "left", MAIN;
    SelectNext, "select-next", "right", MAIN;
    ExtendUp, "extend-up", "shift-up", MAIN;
    ExtendDown, "extend-down", "shift-down", MAIN;
    ExtendPrevious, "extend-previous", "shift-left", MAIN;
    ExtendNext, "extend-next", "shift-right", MAIN;
    SelectAll, "select-all", "secondary-a", MAIN;
    ToggleGrid, "toggle-grid", "g", MAIN;
    OpenPhoto, "open-photo", "enter", MAIN;
    ToggleFolderMenu, "folder-menu", "o", &[Place::MainWindow, Place::FolderMenu];
    OpenFolder, "open-folder", "secondary-o", &[
        Place::MainWindow,
        Place::TagBox,
        Place::EmptyTagBox,
        Place::FolderMenu,
        Place::Process,
    ];
    ZoomToActual, "zoom-actual", "z", MAIN;
    FitToPanel, "zoom-fit", "f", MAIN;
    ZoomIn, "zoom-in", "=", MAIN;
    ZoomOut, "zoom-out", "-", MAIN;
    MarkKeep, "keep", "p", MAIN;
    MarkReject, "reject", "x", MAIN;
    MarkUndecided, "undecided", "u", MAIN;
    SetRating0, "rating-0", "0", MAIN;
    SetRating1, "rating-1", "1", MAIN;
    SetRating2, "rating-2", "2", MAIN;
    SetRating3, "rating-3", "3", MAIN;
    SetRating4, "rating-4", "4", MAIN;
    SetRating5, "rating-5", "5", MAIN;
    SetLabelRed, "label-red", "6", MAIN;
    SetLabelYellow, "label-yellow", "7", MAIN;
    SetLabelGreen, "label-green", "8", MAIN;
    SetLabelBlue, "label-blue", "9", MAIN;
    SetLabelPurple, "label-purple", "secondary-9", MAIN;
    ClearLabel, "label-clear", "l", MAIN;
    UndoEdit, "undo", "secondary-z", &[Place::MainWindow, Place::EmptyTagBox];
    FocusTagInput, "tag", "t", MAIN;
    ShowProcess, "process", "secondary-e", MAIN;
    RunProcess, "process-run", "secondary-enter", PROCESS;
    UndoLastRun, "process-undo", "secondary-z", PROCESS;
    ToggleShortcutHelp, "help", "?", &[Place::MainWindow, Place::ShortcutHelp];
    ShowSettings, "settings", "secondary-,", &[
        Place::MainWindow,
        Place::TagBox,
        Place::EmptyTagBox,
        Place::FolderMenu,
    ];
}

impl Shortcut {
    #[allow(clippy::expect_used)]
    pub fn default_key(self) -> Key {
        Key::parse(self.default_text()).expect("a unit test parses every default key")
    }

    pub fn active_places(self, key: &Key) -> impl Iterator<Item = Place> {
        let types_text = key.types_text();
        self.places()
            .iter()
            .copied()
            .filter(move |place| !(types_text && place.accepts_text()))
    }
}

macro_rules! fixed_key_table {
    ($($action:ident, $key:literal, $places:expr;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum FixedKey {
            $($action,)+
        }

        impl FixedKey {
            pub const ALL: &'static [Self] = &[$(Self::$action,)+];

            fn text(self) -> &'static str {
                match self {
                    $(Self::$action => $key,)+
                }
            }

            pub fn places(self) -> &'static [Place] {
                match self {
                    $(Self::$action => $places,)+
                }
            }
        }
    };
}

fixed_key_table! {
    Close, "escape", &Place::ALL;
    TagSubmit, "enter", TAG_BOX;
    TagPreviousSuggestion, "up", TAG_BOX;
    TagNextSuggestion, "down", TAG_BOX;
    TagLeft, "left", TAG_BOX;
    TagRight, "right", TAG_BOX;
    TagSelectLeft, "shift-left", TAG_BOX;
    TagSelectRight, "shift-right", TAG_BOX;
    TagSelectAll, "secondary-a", TAG_BOX;
    TagHome, "home", TAG_BOX;
    TagEnd, "end", TAG_BOX;
    TagBackspace, "backspace", TAG_BOX;
    TagDelete, "delete", TAG_BOX;
    TagPaste, "secondary-v", TAG_BOX;
    TagCut, "secondary-x", TAG_BOX;
    TagCopy, "secondary-c", TAG_BOX;
    MenuPrevious, "up", FOLDER_MENU;
    MenuNext, "down", FOLDER_MENU;
    MenuConfirm, "enter", FOLDER_MENU;
    SettingsLeft, "left", SETTINGS;
    SettingsRight, "right", SETTINGS;
}

impl FixedKey {
    #[allow(clippy::expect_used)]
    pub fn key(self) -> Key {
        Key::parse(self.text()).expect("a unit test parses every fixed key")
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn key(text: &str) -> Key {
        Key::parse(text).unwrap_or_else(|| panic!("{text} is a key"))
    }

    #[test]
    fn every_table_entry_is_readable_and_has_its_own_name() {
        let names: HashSet<&str> = Shortcut::ALL
            .iter()
            .map(|action| action.stored_name())
            .collect();
        assert_eq!(names.len(), Shortcut::ALL.len());
        for action in Shortcut::ALL {
            assert_eq!(action.default_key().to_string(), action.default_text());
            assert!(!action.places().is_empty(), "{action:?}");
        }
        for fixed in FixedKey::ALL {
            assert_eq!(fixed.key().to_string(), fixed.text());
        }
    }

    #[test]
    fn keys_survive_storage() {
        for text in [
            "a",
            "-",
            "secondary--",
            "?",
            "secondary-alt-shift-k",
            "f35",
            "space",
            "é",
            "secondary-,",
            ">",
        ] {
            assert_eq!(key(text).to_string(), text);
        }
        assert_eq!(key("K"), key("shift-k"));
        assert_eq!(key("shift-secondary-k"), key("secondary-shift-k"));
    }

    #[test]
    fn unreadable_keys_are_refused() {
        for text in [
            "",
            " ",
            "a b",
            "a-b",
            "secondary",
            "secondary-",
            "shift",
            "banana",
            "f0",
            "f01",
            "f36",
            "hyper-k",
            "\n",
            "none",
        ] {
            assert_eq!(Key::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn physical_control_exists_only_on_mac() {
        let control = Key::parse_on("ctrl-k", KeyPlatform::Mac).expect("control on a Mac");
        let command = Key::parse_on("secondary-k", KeyPlatform::Mac).expect("command");
        assert_ne!(control, command);
        assert_eq!(Key::parse_on("ctrl-k", KeyPlatform::Other), None);
        assert_eq!(Key::parse_on("super-k", KeyPlatform::Mac), None);
    }

    #[test]
    fn typing_keys_depend_on_the_platform() {
        let types = |text: &str, platform| {
            Key::parse_on(text, platform)
                .unwrap_or_else(|| panic!("{text} is a key"))
                .types_text_on(platform)
        };
        for platform in [KeyPlatform::Mac, KeyPlatform::Other] {
            for text in ["k", "shift-k", "space", "?", "é"] {
                assert!(types(text, platform), "{text} {platform:?}");
            }
            for text in ["secondary-k", "f5", "enter", "secondary-alt-left"] {
                assert!(!types(text, platform), "{text} {platform:?}");
            }
        }
        assert!(types("alt-k", KeyPlatform::Mac));
        assert!(types("alt-shift-k", KeyPlatform::Mac));
        assert!(!types("secondary-alt-k", KeyPlatform::Mac));
        assert!(!types("ctrl-k", KeyPlatform::Mac));
        assert!(types("secondary-alt-k", KeyPlatform::Other));
        assert!(types("secondary-alt-shift-k", KeyPlatform::Other));
        assert!(!types("alt-k", KeyPlatform::Other));
        assert!(!types("super-k", KeyPlatform::Other));
    }

    #[test]
    fn a_typing_key_leaves_only_the_tag_box() {
        let places = |action: Shortcut, text| action.active_places(&key(text)).collect::<Vec<_>>();
        assert_eq!(places(Shortcut::UndoEdit, "k"), [Place::MainWindow]);
        assert_eq!(
            places(Shortcut::UndoEdit, "secondary-k"),
            [Place::MainWindow, Place::EmptyTagBox]
        );
        assert_eq!(
            places(Shortcut::OpenFolder, "k"),
            [Place::MainWindow, Place::FolderMenu, Place::Process]
        );
    }
}
