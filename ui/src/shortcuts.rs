use gpui::{Action, App, Global, KeyBinding, KeyBindingContextPredicate, Keystroke};
use sortie_core::{FixedKey, Key, KeyModifiers, KeyPlatform, Place, Shortcut, Shortcuts};

use crate::actions::*;
use crate::i18n::{Language, Text, fill};
use crate::{folder_menu, process_panel, shortcut_help, tag_input};

const WINDOW_CONTEXT: &str =
    "SortieWindow && !TagInput && !ProcessPanel && !ShortcutHelp && !FolderMenu && !SettingsScreen";

const TAG_BOX_WITH_TEXT_CONTEXT: &str = "TagInput && !TagInputEmpty";

const SETTINGS_CONTEXT: &str = "SettingsScreen && !ShortcutRecorder";

fn context(place: Place) -> &'static str {
    match place {
        Place::MainWindow => WINDOW_CONTEXT,
        Place::TagBox => TAG_BOX_WITH_TEXT_CONTEXT,
        Place::EmptyTagBox => tag_input::EMPTY_KEY_CONTEXT,
        Place::FolderMenu => folder_menu::KEY_CONTEXT,
        Place::Process => process_panel::KEY_CONTEXT,
        Place::ShortcutHelp => shortcut_help::KEY_CONTEXT,
        Place::Settings => SETTINGS_CONTEXT,
    }
}

fn shortcut_action(shortcut: Shortcut, place: Place) -> Box<dyn Action> {
    match shortcut {
        Shortcut::SelectUp => Box::new(SelectUp),
        Shortcut::SelectDown => Box::new(SelectDown),
        Shortcut::SelectPrevious => Box::new(SelectPrevious),
        Shortcut::SelectNext => Box::new(SelectNext),
        Shortcut::ExtendUp => Box::new(ExtendUp),
        Shortcut::ExtendDown => Box::new(ExtendDown),
        Shortcut::ExtendPrevious => Box::new(ExtendPrevious),
        Shortcut::ExtendNext => Box::new(ExtendNext),
        Shortcut::SelectAll => Box::new(SelectAll),
        Shortcut::ToggleGrid => Box::new(ToggleGrid),
        Shortcut::OpenPhoto => Box::new(OpenPhoto),
        Shortcut::ToggleFolderMenu => Box::new(ToggleFolderMenu),
        Shortcut::OpenFolder => Box::new(OpenFolder),
        Shortcut::ZoomToActual => Box::new(ZoomToActual),
        Shortcut::FitToPanel => Box::new(FitToPanel),
        Shortcut::ZoomIn => Box::new(ZoomIn),
        Shortcut::ZoomOut => Box::new(ZoomOut),
        Shortcut::MarkKeep => Box::new(MarkKeep),
        Shortcut::MarkReject => Box::new(MarkReject),
        Shortcut::MarkUndecided => Box::new(MarkUndecided),
        Shortcut::SetRating0 => Box::new(SetRating0),
        Shortcut::SetRating1 => Box::new(SetRating1),
        Shortcut::SetRating2 => Box::new(SetRating2),
        Shortcut::SetRating3 => Box::new(SetRating3),
        Shortcut::SetRating4 => Box::new(SetRating4),
        Shortcut::SetRating5 => Box::new(SetRating5),
        Shortcut::SetLabelRed => Box::new(SetLabelRed),
        Shortcut::SetLabelYellow => Box::new(SetLabelYellow),
        Shortcut::SetLabelGreen => Box::new(SetLabelGreen),
        Shortcut::SetLabelBlue => Box::new(SetLabelBlue),
        Shortcut::SetLabelPurple => Box::new(SetLabelPurple),
        Shortcut::ClearLabel => Box::new(ClearLabel),
        Shortcut::UndoEdit => Box::new(UndoEdit),
        Shortcut::FocusTagInput => Box::new(FocusTagInput),
        Shortcut::ShowProcess => Box::new(ShowProcess),
        Shortcut::RunProcess => Box::new(RunProcess),
        Shortcut::UndoLastRun => Box::new(UndoLastRun),
        Shortcut::ToggleShortcutHelp if place == Place::ShortcutHelp => Box::new(CloseShortcutHelp),
        Shortcut::ToggleShortcutHelp => Box::new(ToggleShortcutHelp),
        Shortcut::ShowSettings => Box::new(ShowSettings),
    }
}

fn close_action(place: Place) -> Option<Box<dyn Action>> {
    match place {
        Place::MainWindow => None,
        Place::TagBox | Place::EmptyTagBox => Some(Box::new(tag_input::Cancel)),
        Place::FolderMenu => Some(Box::new(ToggleFolderMenu)),
        Place::Process => Some(Box::new(CloseProcess)),
        Place::ShortcutHelp => Some(Box::new(CloseShortcutHelp)),
        Place::Settings => Some(Box::new(CloseSettings)),
    }
}

fn fixed_action(fixed: FixedKey, place: Place) -> Option<Box<dyn Action>> {
    Some(match fixed {
        FixedKey::Close => return close_action(place),
        FixedKey::TagSubmit => Box::new(tag_input::Submit),
        FixedKey::TagPreviousSuggestion => Box::new(tag_input::HighlightPrevious),
        FixedKey::TagNextSuggestion => Box::new(tag_input::HighlightNext),
        FixedKey::TagLeft => Box::new(tag_input::Left),
        FixedKey::TagRight => Box::new(tag_input::Right),
        FixedKey::TagSelectLeft => Box::new(tag_input::SelectLeft),
        FixedKey::TagSelectRight => Box::new(tag_input::SelectRight),
        FixedKey::TagSelectAll => Box::new(tag_input::SelectAll),
        FixedKey::TagHome => Box::new(tag_input::Home),
        FixedKey::TagEnd => Box::new(tag_input::End),
        FixedKey::TagBackspace => Box::new(tag_input::Backspace),
        FixedKey::TagDelete => Box::new(tag_input::Delete),
        FixedKey::TagPaste => Box::new(tag_input::Paste),
        FixedKey::TagCut => Box::new(tag_input::Cut),
        FixedKey::TagCopy => Box::new(tag_input::Copy),
        FixedKey::MenuPrevious => Box::new(PreviousFolderChoice),
        FixedKey::MenuNext => Box::new(NextFolderChoice),
        FixedKey::MenuConfirm => Box::new(ConfirmFolderChoice),
        FixedKey::SettingsPrevious => Box::new(PreviousSetting),
        FixedKey::SettingsNext => Box::new(NextSetting),
        FixedKey::SettingsConfirm => Box::new(ConfirmSetting),
        FixedKey::SettingsReset | FixedKey::SettingsResetForward => Box::new(ResetSetting),
        FixedKey::SettingsLeft => Box::new(PreviousSettingChoice),
        FixedKey::SettingsRight => Box::new(NextSettingChoice),
    })
}

fn binding(key: &Key, action: Box<dyn Action>, place: Place, cx: &App) -> Option<KeyBinding> {
    let predicate = KeyBindingContextPredicate::parse(context(place)).ok()?;
    KeyBinding::load(
        &key.to_string(),
        action,
        Some(predicate.into()),
        false,
        None,
        cx,
    )
    .ok()
}

fn fixed_bindings(cx: &App) -> Vec<KeyBinding> {
    FixedKey::ALL
        .iter()
        .flat_map(|fixed| fixed.places().iter().map(move |place| (*fixed, *place)))
        .filter_map(|(fixed, place)| binding(&fixed.key(), fixed_action(fixed, place)?, place, cx))
        .collect()
}

fn shortcut_bindings(shortcuts: &Shortcuts, cx: &App) -> Vec<KeyBinding> {
    let mut bindings = Vec::new();
    for shortcut in Shortcut::ALL {
        if let Some(key) = shortcuts.key(*shortcut) {
            bindings.extend(
                shortcut
                    .active_places(key)
                    .filter_map(|place| binding(key, shortcut_action(*shortcut, place), place, cx)),
            );
        }
    }
    bindings
}

struct ActiveShortcuts(Shortcuts);

impl Global for ActiveShortcuts {}

pub fn bind_keys(cx: &mut App) {
    install(Shortcuts::default(), cx);
}

pub fn use_shortcuts(shortcuts: &Shortcuts, cx: &mut App) {
    let unchanged = cx
        .try_global::<ActiveShortcuts>()
        .is_some_and(|active| active.0 == *shortcuts);
    if !unchanged {
        install(shortcuts.clone(), cx);
    }
}

fn install(shortcuts: Shortcuts, cx: &mut App) {
    let mut bindings = shortcut_bindings(&shortcuts, cx);
    bindings.extend(fixed_bindings(cx));
    cx.clear_key_bindings();
    cx.bind_keys(bindings);
    cx.set_global(ActiveShortcuts(shortcuts));
}

pub fn recorded_key(keystroke: &Keystroke) -> Option<Key> {
    record_on(keystroke, KeyPlatform::HOST)
}

fn record_on(keystroke: &Keystroke, platform: KeyPlatform) -> Option<Key> {
    if keystroke.is_modifier_key() || keystroke.is_ime_in_progress() {
        return None;
    }
    let held = keystroke.modifiers;
    let (secondary, control, system) = match platform {
        KeyPlatform::Mac => (held.platform, held.control, false),
        KeyPlatform::Other => (held.control, false, held.platform),
    };
    let modifiers = KeyModifiers {
        secondary,
        control,
        alt: held.alt,
        shift: held.shift,
        system,
        function: held.function,
    };
    let pressed = Key::new(modifiers, &keystroke.key);
    let only_shift = KeyModifiers {
        shift: true,
        ..KeyModifiers::default()
    };
    let shifted_symbol = modifiers == only_shift && is_symbol(&keystroke.key);
    if pressed.is_some() && !shifted_symbol {
        return pressed;
    }
    let typed = keystroke
        .key_char
        .as_deref()
        .filter(|typed| is_symbol(typed) && !held.control && !held.platform)
        .and_then(|typed| Key::new(KeyModifiers::default(), typed));
    typed.or(pressed)
}

fn is_symbol(text: &str) -> bool {
    text.chars().count() == 1 && text.to_lowercase() == text.to_uppercase()
}

pub fn key_text(shortcut: Shortcut, cx: &App) -> Option<String> {
    let active = cx.try_global::<ActiveShortcuts>()?;
    let key = active.0.key(shortcut)?;
    Some(key_label(key, Language::current(cx)))
}

pub fn text_with_key(text: Text, shortcut: Shortcut, cx: &App) -> String {
    let text = text.get(Language::current(cx));
    match key_text(shortcut, cx) {
        Some(key) => format!("{text} ({key})"),
        None => text.to_string(),
    }
}

pub fn close_label(language: Language) -> String {
    let key = key_label(&FixedKey::Close.key(), language);
    fill(Text::CloseWithKey.get(language), &[("key", &key)])
}

pub fn key_label(key: &Key, language: Language) -> String {
    label_on(key, language, KeyPlatform::HOST)
}

fn label_on(key: &Key, language: Language, platform: KeyPlatform) -> String {
    let modifiers = key.modifiers();
    let (secondary, alt) = match platform {
        KeyPlatform::Mac => ("Cmd", "Option"),
        KeyPlatform::Other => ("Ctrl", "Alt"),
    };
    let system = if cfg!(target_os = "windows") {
        "Win"
    } else {
        "Super"
    };
    let held = [
        (modifiers.control, "Ctrl"),
        (modifiers.secondary, secondary),
        (modifiers.alt, alt),
        (modifiers.shift, Text::KeyShift.get(language)),
        (modifiers.system, system),
        (modifiers.function, "Fn"),
    ];
    held.into_iter()
        .filter(|(held, _)| *held)
        .map(|(_, word)| word.to_string())
        .chain([name_label(key.name(), language)])
        .collect::<Vec<_>>()
        .join("+")
}

fn name_label(name: &str, language: Language) -> String {
    let text = match name {
        "enter" => Text::KeyEnter,
        "escape" => Text::KeyEscape,
        "space" => Text::KeySpace,
        "backspace" => Text::KeyBackspace,
        "delete" => Text::KeyDelete,
        "insert" => Text::KeyInsert,
        "up" => Text::KeyUp,
        "down" => Text::KeyDown,
        "left" => Text::KeyLeft,
        "right" => Text::KeyRight,
        "home" => Text::KeyHome,
        "end" => Text::KeyEnd,
        "pageup" => Text::KeyPageUp,
        "pagedown" => Text::KeyPageDown,
        _ => return capitalized(name),
    };
    text.get(language).to_string()
}

fn capitalized(name: &str) -> String {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return String::new();
    };
    let mut upper = first.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(single), None) => format!("{single}{}", characters.as_str()),
        _ => name.to_string(),
    }
}

pub fn shortcut_name(shortcut: Shortcut, language: Language) -> String {
    let stars = |count: &str| fill(Text::DescRateStars.get(language), &[("stars", count)]);
    let text = match shortcut {
        Shortcut::SelectUp => Text::DescSelectUp,
        Shortcut::SelectDown => Text::DescSelectDown,
        Shortcut::SelectPrevious => Text::DescSelectPrevious,
        Shortcut::SelectNext => Text::DescSelectNext,
        Shortcut::ExtendUp => Text::DescExtendUp,
        Shortcut::ExtendDown => Text::DescExtendDown,
        Shortcut::ExtendPrevious => Text::DescExtendPrevious,
        Shortcut::ExtendNext => Text::DescExtendNext,
        Shortcut::SelectAll => Text::DescSelectAll,
        Shortcut::ToggleGrid => Text::DescGrid,
        Shortcut::OpenPhoto => Text::DescOpenPhoto,
        Shortcut::ToggleFolderMenu => Text::DescFolderMenu,
        Shortcut::OpenFolder => Text::DescOpen,
        Shortcut::ZoomToActual => Text::DescZoomActual,
        Shortcut::FitToPanel => Text::DescFit,
        Shortcut::ZoomIn => Text::DescZoomIn,
        Shortcut::ZoomOut => Text::DescZoomOut,
        Shortcut::MarkKeep => Text::DescKeep,
        Shortcut::MarkReject => Text::DescReject,
        Shortcut::MarkUndecided => Text::DescUndecided,
        Shortcut::SetRating0 => Text::DescClearRating,
        Shortcut::SetRating1 => return stars("1"),
        Shortcut::SetRating2 => return stars("2"),
        Shortcut::SetRating3 => return stars("3"),
        Shortcut::SetRating4 => return stars("4"),
        Shortcut::SetRating5 => return stars("5"),
        Shortcut::SetLabelRed => Text::DescRed,
        Shortcut::SetLabelYellow => Text::DescYellow,
        Shortcut::SetLabelGreen => Text::DescGreen,
        Shortcut::SetLabelBlue => Text::DescBlue,
        Shortcut::SetLabelPurple => Text::DescPurple,
        Shortcut::ClearLabel => Text::DescClearLabel,
        Shortcut::UndoEdit => Text::DescUndo,
        Shortcut::FocusTagInput => Text::DescFocusTag,
        Shortcut::ShowProcess => Text::DescProcess,
        Shortcut::RunProcess => Text::DescRunProcess,
        Shortcut::UndoLastRun => Text::UndoLastRun,
        Shortcut::ToggleShortcutHelp => Text::DescHelp,
        Shortcut::ShowSettings => Text::DescSettings,
    };
    text.get(language).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(text: &str, language: Language, platform: KeyPlatform) -> String {
        let key = Key::parse_on(text, platform).expect("key");
        label_on(&key, language, platform)
    }

    #[test]
    fn keys_are_named_for_the_platform_and_language() {
        use KeyPlatform::{Mac, Other};
        for (text, language, platform, expected) in [
            ("secondary-o", Language::En, Other, "Ctrl+O"),
            ("secondary-o", Language::En, Mac, "Cmd+O"),
            ("ctrl-o", Language::En, Mac, "Ctrl+O"),
            ("alt-o", Language::En, Mac, "Option+O"),
            ("shift-up", Language::En, Other, "Shift+Up"),
            ("shift-up", Language::Fr, Other, "Maj+Haut"),
            ("enter", Language::Fr, Other, "Entrée"),
            ("escape", Language::Fr, Other, "Échap"),
            ("f5", Language::En, Other, "F5"),
            ("é", Language::Fr, Other, "É"),
            ("ß", Language::En, Other, "ß"),
            ("-", Language::En, Other, "-"),
        ] {
            assert_eq!(label(text, language, platform), expected);
        }
    }

    #[test]
    fn every_shortcut_has_its_own_name_in_both_languages() {
        for shortcut in Shortcut::ALL {
            let english = shortcut_name(*shortcut, Language::En);
            let french = shortcut_name(*shortcut, Language::Fr);
            assert_ne!(english, french, "{shortcut:?}");
            for other in Shortcut::ALL.iter().filter(|other| *other != shortcut) {
                assert_ne!(english, shortcut_name(*other, Language::En));
                assert_ne!(french, shortcut_name(*other, Language::Fr));
            }
        }
    }

    fn recorded(text: &str, platform: KeyPlatform) -> Option<String> {
        let os = match platform {
            KeyPlatform::Mac => gpui::OperatingSystem::Mac,
            KeyPlatform::Other => gpui::OperatingSystem::Linux,
        };
        let keystroke = Keystroke::parse_with_os(text, os).expect("keystroke");
        record_on(&keystroke, platform).map(|key| key.to_string())
    }

    #[test]
    fn a_recorded_key_has_one_form_however_it_is_reported() {
        use KeyPlatform::{Mac, Other};
        for platform in [Mac, Other] {
            for (pressed, expected) in [
                ("?->?", "?"),
                ("shift-/->?", "?"),
                ("shift-p->P", "shift-p"),
                ("shift-up", "shift-up"),
                ("shift-space-> ", "shift-space"),
                ("2->é", "2"),
                ("é->é", "é"),
                ("eurosign->€", "€"),
                ("secondary-,", "secondary-,"),
                ("secondary--", "secondary--"),
            ] {
                assert_eq!(
                    recorded(pressed, platform).as_deref(),
                    Some(expected),
                    "{pressed} {platform:?}"
                );
            }
            for ignored in ["shift", "ctrl", "alt", "^", "audiomute"] {
                assert_eq!(recorded(ignored, platform), None, "{ignored}");
            }
        }
        assert_eq!(recorded("ctrl-k", Mac).as_deref(), Some("ctrl-k"));
        assert_eq!(recorded("cmd-k", Mac).as_deref(), Some("secondary-k"));
        assert_eq!(recorded("alt-k->˚", Mac).as_deref(), Some("alt-k"));
        assert_eq!(recorded("ctrl-k", Other).as_deref(), Some("secondary-k"));
        assert_eq!(recorded("super-k", Other).as_deref(), Some("super-k"));
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_recorded_key_matches_the_same_press_again() {
        let os = gpui::OperatingSystem::Linux;
        for pressed in [
            "shift-/->?",
            "2->é",
            "eurosign->€",
            "alt-k->˚",
            "shift-p->P",
            "ctrl-shift-k",
        ] {
            let keystroke = Keystroke::parse_with_os(pressed, os).expect("keystroke");
            let key = record_on(&keystroke, KeyPlatform::Other).expect("key");
            let bound = Keystroke::parse_with_os(&key.to_string(), os).expect("bound");
            let bound = gpui::KeybindingKeystroke::from_keystroke(bound);
            assert!(keystroke.should_match(&bound), "{pressed} as {key}");
        }
    }
}
