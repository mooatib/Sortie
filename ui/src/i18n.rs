use gpui::{App, Global};
use sortie_core::{FileKind, Label};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    En,
    Fr,
}

impl Global for Language {}

impl Language {
    pub fn from_locale(locale: &str) -> Self {
        match locale.get(..2) {
            Some(prefix) if prefix.eq_ignore_ascii_case("fr") => Self::Fr,
            _ => Self::En,
        }
    }

    pub fn from_env() -> Self {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
            .map_or(Self::En, |locale| Self::from_locale(&locale))
    }

    pub fn current(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or(Self::En)
    }
}

fn pick(language: Language, en: &'static str, fr: &'static str) -> &'static str {
    match language {
        Language::En => en,
        Language::Fr => fr,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Text {
    SortBy,
    ViewPhoto,
    ProcessButton,
    FileDetails,
    ZoomFit,
    PhotoPosition,
    EarlierFiles,
    LaterFiles,
    WelcomeTitle,
    WelcomeHint,
    DescOpenPhoto,
    NoFileSelected,
    FilesSelected,
    Decision,
    Rating,
    Label,
    Tag,
    Path,
    Type,
    Size,
    Modified,
    ModifiedUtc,
    Created,
    DecisionKeep,
    DecisionReject,
    DecisionUndecided,
    Mixed,
    NoneLabel,
    FilterAll,
    FilterAny,
    FileOne,
    FileMany,
    ItemOne,
    ItemMany,
    SymlinkOne,
    SymlinkMany,
    Name,
    Gps,
    LabelRed,
    LabelYellow,
    LabelGreen,
    LabelBlue,
    LabelPurple,
    SomeTag,
    Scanning,
    OpenFolderButton,
    OpenFolder,
    UnreadItems,
    SkippedSymlinks,
    Filter,
    ClearFilters,
    IncludeSubfolders,
    RecentFolders,
    NoRecentFolders,
    FilesShown,
    FolderPickerFailed,
    TagNotAdded,
    SaveEarlierFailed,
    DecisionsNotLoaded,
    SaveChangesFailed,
    SaveSettingsFailed,
    SettingsNotLoaded,
    NoDataFolder,
    ViewGrid,
    ViewList,
    Loading,
    NoPreview,
    PixelMismatch,
    AddTagPlaceholder,
    KindImage,
    KindRaw,
    KindVideo,
    KindOther,
    ShortcutsTitle,
    ShortcutsClose,
    SectionBrowse,
    SectionView,
    SectionDecide,
    SectionGeneral,
    DescUpDown,
    DescLeftRight,
    DescShiftUpDown,
    DescShiftLeftRight,
    DescSelectAll,
    DescGrid,
    DescFolderMenu,
    DescOpen,
    DescZoomActual,
    DescFit,
    DescZoomIn,
    DescZoomOut,
    DescKeep,
    DescReject,
    DescUndecided,
    DescRating,
    DescLabels,
    DescPurple,
    DescClearLabel,
    DescFocusTag,
    DescEnter,
    DescHomeEnd,
    DescBackspace,
    DescClipboard,
    DescProcess,
    DescRunProcess,
    DescUndo,
    DescHelp,
    DescEscape,
    ProcessTitle,
    PresetDateTag,
    PresetDate,
    PresetYmd,
    PresetNone,
    ChooseTargetPrompt,
    RunCopy,
    RunMove,
    RunCopyAndMove,
    RunSidecars,
    OptionsLabel,
    FolderToCreateOne,
    FolderToCreateMany,
    RenamedClashOne,
    RenamedClashMany,
    SidecarsMerged,
    SkippedOne,
    SkippedMany,
    SidecarProblemOne,
    SidecarProblemMany,
    CancelButton,
    UndoLastRun,
    RunNumber,
    NoDataFolderRun,
    FilesMoved,
    PlanRan,
    RunProgress,
    VerbCopying,
    VerbMoving,
    Starting,
    PastCopiedOne,
    PastCopiedMany,
    PastMovedOne,
    PastMovedMany,
    WrittenOne,
    WrittenMany,
    FailedWord,
    Cancelled,
    RunFailed,
    UndoingNow,
    UndoDone,
    UndoneOne,
    UndoneMany,
    UndoFailed,
    OutputLabel,
    Copy,
    Move,
    OrganizeInPlace,
    MoveRejected,
    WriteSidecars,
    InsideFolder,
    NoFolderChosen,
    Target,
    ChooseFolder,
    Folders,
    ExampleBase,
    ExamplePath,
    MoreCount,
    PlanningNow,
    ReadingDates,
    ChooseTargetPlan,
    ToCopy,
    ToMove,
    NothingToDo,
    SidecarOne,
    SidecarMany,
    SidecarsToWrite,
    SkippedHeading,
    SidecarProblemsHeading,
    Renamed,
    CloseWithKey,
    SourceFolderRoot,
    TargetFolderRoot,
    InSourceFolder,
    InTargetFolder,
    CannotCreate,
    RunStoppedUnexpectedly,
    CloseWhileBusy,
    SettingsTitle,
    ThemeSetting,
    ThemeSystem,
    ThemeLight,
    ThemeDark,
    DescSettings,
    DescSelectUp,
    DescSelectDown,
    DescSelectPrevious,
    DescSelectNext,
    DescExtendUp,
    DescExtendDown,
    DescExtendPrevious,
    DescExtendNext,
    DescClearRating,
    DescRateStars,
    DescRed,
    DescYellow,
    DescGreen,
    DescBlue,
    DescMenuKeys,
    DescSuggestions,
    DescCursor,
    DescTagSelection,
    DescTagSelectAll,
    DescSettingsMove,
    DescSettingsChoice,
    DescSettingsConfirm,
    DescSettingsReset,
    DoubleClick,
    NoKey,
    KeyOr,
    KeyShift,
    KeyEnter,
    KeyEscape,
    KeySpace,
    KeyBackspace,
    KeyDelete,
    KeyInsert,
    KeyUp,
    KeyDown,
    KeyLeft,
    KeyRight,
    KeyHome,
    KeyEnd,
    KeyPageUp,
    KeyPageDown,
    SettingsKeysHint,
    PressKey,
    RecordingHint,
    ResetShortcut,
    ResetAllShortcuts,
    ShowAllShortcuts,
    ReplaceShortcut,
    KeyIsUsed,
    KeyIsFixed,
    PlaceMainWindow,
    PlaceTagBox,
    PlaceFolderMenu,
    PlaceProcess,
    PlaceShortcutHelp,
    PlaceSettings,
}

impl Text {
    pub fn get(self, language: Language) -> &'static str {
        match self {
            Self::SortBy => pick(language, "Sort by", "Trier par"),
            Self::ViewPhoto => pick(language, "Photo", "Photo"),
            Self::ProcessButton => pick(language, "Process…", "Traiter…"),
            Self::FileDetails => pick(language, "File details", "Détails du fichier"),
            Self::ZoomFit => pick(language, "Fit", "Ajusté"),
            Self::PhotoPosition => {
                pick(language, "{position} of {total}", "{position} sur {total}")
            }
            Self::EarlierFiles => pick(
                language,
                "Show earlier files",
                "Afficher les fichiers précédents",
            ),
            Self::LaterFiles => pick(
                language,
                "Show later files",
                "Afficher les fichiers suivants",
            ),
            Self::WelcomeTitle => pick(
                language,
                "Open a folder to start sorting",
                "Ouvrez un dossier pour commencer le tri",
            ),
            Self::WelcomeHint => pick(
                language,
                "Keep, reject, rate and tag your files. Nothing moves on disk until you run Process.",
                "Gardez, rejetez, notez et étiquetez vos fichiers. Rien ne bouge sur le disque avant le traitement.",
            ),
            Self::DescOpenPhoto => pick(
                language,
                "Open the selected file in the photo view",
                "Ouvrir le fichier sélectionné dans la vue photo",
            ),
            Self::NoFileSelected => pick(language, "No file selected", "Aucun fichier sélectionné"),
            Self::FilesSelected => pick(
                language,
                "{count} files selected",
                "{count} fichiers sélectionnés",
            ),
            Self::Decision => pick(language, "Decision", "Décision"),
            Self::Rating => pick(language, "Rating", "Note"),
            Self::Label => pick(language, "Label", "Étiquette"),
            Self::Tag => pick(language, "Tag", "Tag"),
            Self::Path => pick(language, "Path", "Chemin"),
            Self::Type => pick(language, "Type", "Type"),
            Self::Size => pick(language, "Size", "Taille"),
            Self::Modified => pick(language, "Modified", "Modifié"),
            Self::ModifiedUtc => pick(language, "Modified (UTC)", "Modifié (UTC)"),
            Self::Created => pick(language, "Created", "Créé"),
            Self::DecisionKeep => pick(language, "Keep", "Garder"),
            Self::DecisionReject => pick(language, "Reject", "Rejeter"),
            Self::DecisionUndecided => pick(language, "Undecided", "Non décidé"),
            Self::Mixed => pick(language, "mixed", "mixte"),
            Self::NoneLabel => pick(language, "None", "Aucun"),
            Self::FilterAll => pick(language, "All", "Tous"),
            Self::FilterAny => pick(language, "Any", "Peu importe"),
            Self::FileOne => pick(language, "file", "fichier"),
            Self::FileMany => pick(language, "files", "fichiers"),
            Self::ItemOne => pick(language, "item", "élément"),
            Self::ItemMany => pick(language, "items", "éléments"),
            Self::SymlinkOne => pick(language, "symlink", "lien symbolique"),
            Self::SymlinkMany => pick(language, "symlinks", "liens symboliques"),
            Self::Name => pick(language, "Name", "Nom"),
            Self::Gps => pick(language, "GPS", "GPS"),
            Self::LabelRed => pick(language, "Red", "Rouge"),
            Self::LabelYellow => pick(language, "Yellow", "Jaune"),
            Self::LabelGreen => pick(language, "Green", "Vert"),
            Self::LabelBlue => pick(language, "Blue", "Bleu"),
            Self::LabelPurple => pick(language, "Purple", "Pourpre"),
            Self::SomeTag => pick(language, "{name} (some)", "{name} (certains)"),
            Self::Scanning => pick(language, "Scanning…", "Analyse en cours…"),
            Self::OpenFolderButton => pick(language, "Open folder…", "Ouvrir un dossier…"),
            Self::OpenFolder => pick(language, "Open folder", "Ouvrir un dossier"),
            Self::UnreadItems => pick(
                language,
                "{count} {item} could not be read",
                "Lecture impossible : {count} {item}",
            ),
            Self::SkippedSymlinks => pick(
                language,
                "{count} {symlink} skipped",
                "Ignorés : {count} {symlink}",
            ),
            Self::Filter => pick(language, "Filter", "Filtres"),
            Self::ClearFilters => pick(language, "Clear filters", "Effacer les filtres"),
            Self::IncludeSubfolders => {
                pick(language, "Include subfolders", "Inclure les sous-dossiers")
            }
            Self::RecentFolders => pick(language, "Recent folders", "Dossiers récents"),
            Self::NoRecentFolders => pick(language, "No recent folders", "Aucun dossier récent"),
            Self::FilesShown => pick(
                language,
                "{shown} of {total} files",
                "{shown} sur {total} fichiers",
            ),
            Self::FolderPickerFailed => pick(
                language,
                "Could not open the folder picker: {error}",
                "Impossible d'ouvrir le sélecteur de dossier : {error}",
            ),
            Self::TagNotAdded => pick(
                language,
                "Tag not added: {error}",
                "Tag non ajouté : {error}",
            ),
            Self::SaveEarlierFailed => pick(
                language,
                "Could not save earlier decisions: {error}",
                "Impossible d'enregistrer les décisions précédentes : {error}",
            ),
            Self::DecisionsNotLoaded => pick(
                language,
                "Decisions could not be loaded: {error}",
                "Impossible de charger les décisions : {error}",
            ),
            Self::SaveChangesFailed => pick(
                language,
                "Could not save changes: {error}",
                "Impossible d'enregistrer les modifications : {error}",
            ),
            Self::SaveSettingsFailed => pick(
                language,
                "Could not save settings: {error}",
                "Impossible d'enregistrer les réglages : {error}",
            ),
            Self::SettingsNotLoaded => pick(
                language,
                "Settings could not be loaded: {error}",
                "Impossible de charger les réglages : {error}",
            ),
            Self::NoDataFolder => pick(
                language,
                "No data folder found: decisions and settings will not be saved.",
                "Aucun dossier de données trouvé : les décisions et les réglages ne seront pas enregistrés.",
            ),
            Self::ViewGrid => pick(language, "Grid", "Grille"),
            Self::ViewList => pick(language, "List", "Liste"),
            Self::Loading => pick(language, "Loading…", "Chargement…"),
            Self::NoPreview => pick(language, "No preview", "Aperçu indisponible"),
            Self::PixelMismatch => pick(
                language,
                "decoded pixels do not match the image size",
                "les pixels décodés ne correspondent pas à la taille de l'image",
            ),
            Self::AddTagPlaceholder => pick(language, "Add tag…", "Ajouter un tag…"),
            Self::KindImage => pick(language, "Image", "Image"),
            Self::KindRaw => pick(language, "RAW", "RAW"),
            Self::KindVideo => pick(language, "Video", "Vidéo"),
            Self::KindOther => pick(language, "Other", "Autre"),
            Self::ShortcutsTitle => pick(language, "Keyboard shortcuts", "Raccourcis clavier"),
            Self::ShortcutsClose => pick(
                language,
                "Press {keys} to close",
                "Appuyez sur {keys} pour fermer",
            ),
            Self::SectionBrowse => pick(language, "Browse files", "Parcourir les fichiers"),
            Self::SectionView => pick(language, "View the image", "Afficher l'image"),
            Self::SectionDecide => pick(language, "Decide and label", "Décider et étiqueter"),
            Self::SectionGeneral => pick(language, "General", "Général"),
            Self::DescUpDown => pick(
                language,
                "Select the file above or below",
                "Sélectionner le fichier au-dessus ou en dessous",
            ),
            Self::DescLeftRight => pick(
                language,
                "Select the previous or next file",
                "Sélectionner le fichier précédent ou suivant",
            ),
            Self::DescShiftUpDown => pick(
                language,
                "Extend the file selection up or down",
                "Étendre la sélection de fichiers vers le haut ou le bas",
            ),
            Self::DescShiftLeftRight => pick(
                language,
                "Extend the file selection to the previous or next file",
                "Étendre la sélection au fichier précédent ou suivant",
            ),
            Self::DescSelectAll => pick(
                language,
                "Select all files",
                "Sélectionner tous les fichiers",
            ),
            Self::DescGrid => pick(
                language,
                "Switch between photo and grid view",
                "Basculer entre la photo et la grille",
            ),
            Self::DescFolderMenu => pick(
                language,
                "Open the folder menu",
                "Ouvrir le menu des dossiers",
            ),
            Self::DescOpen => pick(language, "Open a folder", "Ouvrir un dossier"),
            Self::DescZoomActual => pick(
                language,
                "Zoom the image to actual size",
                "Zoomer l'image à sa taille réelle",
            ),
            Self::DescFit => pick(
                language,
                "Fit the image to the panel",
                "Ajuster l'image au panneau",
            ),
            Self::DescZoomIn => pick(
                language,
                "Zoom in, or enlarge the grid tiles",
                "Zoomer, ou agrandir les vignettes de la grille",
            ),
            Self::DescZoomOut => pick(
                language,
                "Zoom out, or shrink the grid tiles",
                "Dézoomer, ou réduire les vignettes de la grille",
            ),
            Self::DescKeep => pick(
                language,
                "Keep the selected files",
                "Garder les fichiers sélectionnés",
            ),
            Self::DescReject => pick(
                language,
                "Reject the selected files",
                "Rejeter les fichiers sélectionnés",
            ),
            Self::DescUndecided => pick(
                language,
                "Mark the selected files undecided",
                "Marquer les fichiers sélectionnés comme non décidés",
            ),
            Self::DescRating => pick(
                language,
                "Clear the rating, or rate 1 to 5 stars, keep undecided files and go to the next one",
                "Effacer la note, ou noter de 1 à 5 étoiles, garder les fichiers non décidés et passer au suivant",
            ),
            Self::DescLabels => pick(
                language,
                "Set the label to red, yellow, green or blue",
                "Définir l'étiquette en rouge, jaune, vert ou bleu",
            ),
            Self::DescPurple => pick(
                language,
                "Set the label to purple",
                "Définir l'étiquette en pourpre",
            ),
            Self::DescClearLabel => pick(language, "Clear the label", "Effacer l'étiquette"),
            Self::DescFocusTag => pick(
                language,
                "Focus the tag box",
                "Placer le curseur dans la zone de tag",
            ),
            Self::DescEnter => pick(
                language,
                "Add the typed tag to the selected files",
                "Ajouter le tag saisi aux fichiers sélectionnés",
            ),
            Self::DescHomeEnd => pick(
                language,
                "Move to the start or end of the tag text",
                "Aller au début ou à la fin du texte du tag",
            ),
            Self::DescBackspace => pick(
                language,
                "Delete text in the tag box",
                "Supprimer du texte dans la zone de tag",
            ),
            Self::DescClipboard => pick(
                language,
                "Paste, cut or copy in the tag box",
                "Coller, couper ou copier dans la zone de tag",
            ),
            Self::DescRunProcess => pick(language, "Run the process", "Lancer le traitement"),
            Self::DescUndo => pick(
                language,
                "Undo the last decision, rating, label or tag",
                "Annuler la dernière décision, note, étiquette ou tag",
            ),
            Self::DescProcess => pick(
                language,
                "Open the Process panel to preview the moves, then run them",
                "Ouvrir le panneau Traitement pour prévisualiser les déplacements, puis les lancer",
            ),
            Self::DescHelp => pick(
                language,
                "Show or hide this list",
                "Afficher ou masquer cette liste",
            ),
            Self::DescEscape => pick(
                language,
                "Close this list, Settings or the Process panel, or cancel tag entry",
                "Fermer cette liste, les réglages ou le panneau Traitement, ou annuler la saisie du tag",
            ),
            Self::ProcessTitle => pick(language, "Process", "Traitement"),
            Self::PresetDateTag => {
                pick(language, "Year / Month-Day Tag", "Année / Mois-Jour + tag")
            }
            Self::PresetDate => pick(language, "Year / Month-Day", "Année / Mois-Jour"),
            Self::PresetYmd => pick(language, "Year-Month-Day", "Année-Mois-Jour"),
            Self::PresetNone => pick(language, "No folders", "Aucun dossier"),
            Self::ChooseTargetPrompt => pick(
                language,
                "Choose target folder",
                "Choisir le dossier de destination",
            ),
            Self::RunCopy => pick(language, "Copy {count} {file}", "Copier {count} {file}"),
            Self::RunMove => pick(language, "Move {count} {file}", "Déplacer {count} {file}"),
            Self::RunCopyAndMove => pick(
                language,
                "Copy {copied}, move {moved}",
                "Copier {copied}, déplacer {moved}",
            ),
            Self::RunSidecars => pick(
                language,
                "Write {count} XMP {sidecar}",
                "Écrire {count} {sidecar}",
            ),
            Self::OptionsLabel => pick(language, "Options", "Options"),
            Self::FolderToCreateOne => {
                pick(language, "{count} new folder", "{count} nouveau dossier")
            }
            Self::FolderToCreateMany => {
                pick(language, "{count} new folders", "{count} nouveaux dossiers")
            }
            Self::RenamedClashOne => pick(
                language,
                "{count} renamed to avoid a clash",
                "{count} renommé pour éviter un conflit",
            ),
            Self::RenamedClashMany => pick(
                language,
                "{count} renamed to avoid a clash",
                "{count} renommés pour éviter un conflit",
            ),
            Self::SidecarsMerged => pick(
                language,
                "{count} merged into existing XMP",
                "dont {count} dans un XMP existant",
            ),
            Self::SkippedOne => pick(language, "{count} skipped", "{count} ignoré"),
            Self::SkippedMany => pick(language, "{count} skipped", "{count} ignorés"),
            Self::SidecarProblemOne => pick(
                language,
                "{count} sidecar problem",
                "{count} problème de sidecar",
            ),
            Self::SidecarProblemMany => pick(
                language,
                "{count} sidecar problems",
                "{count} problèmes de sidecar",
            ),
            Self::CancelButton => pick(language, "Cancel", "Annuler"),
            Self::UndoLastRun => pick(language, "Undo last run", "Annuler la dernière exécution"),
            Self::RunNumber => pick(language, "run #{run}", "exécution n° {run}"),
            Self::NoDataFolderRun => pick(
                language,
                "No data folder found: a run cannot be journaled, so it cannot be started.",
                "Aucun dossier de données trouvé : une exécution ne peut pas être journalisée, elle ne peut donc pas démarrer.",
            ),
            Self::FilesMoved => pick(
                language,
                "Files were moved. Reopen the folder to plan again.",
                "Les fichiers ont été déplacés. Rouvrez le dossier pour planifier à nouveau.",
            ),
            Self::PlanRan => pick(
                language,
                "This plan has run. Change a setting to plan again.",
                "Ce plan a été exécuté. Modifiez un réglage pour planifier à nouveau.",
            ),
            Self::RunProgress => pick(
                language,
                "{verb} {done} of {total}: {current}",
                "{verb} {done} sur {total} : {current}",
            ),
            Self::VerbCopying => pick(language, "Copying", "Copie en cours"),
            Self::VerbMoving => pick(language, "Moving", "Déplacement en cours"),
            Self::Starting => pick(language, "Starting…", "Démarrage…"),
            Self::PastCopiedOne => pick(language, "copied", "copié"),
            Self::PastCopiedMany => pick(language, "copied", "copiés"),
            Self::PastMovedOne => pick(language, "moved", "déplacé"),
            Self::PastMovedMany => pick(language, "moved", "déplacés"),
            Self::WrittenOne => pick(language, "written", "écrit"),
            Self::WrittenMany => pick(language, "written", "écrits"),
            Self::FailedWord => pick(language, "failed", "en échec"),
            Self::Cancelled => pick(language, ", cancelled", ", annulé"),
            Self::RunFailed => pick(
                language,
                "The run failed: {message}",
                "L'exécution a échoué : {message}",
            ),
            Self::UndoingNow => pick(language, "Undoing…", "Annulation en cours…"),
            Self::UndoDone => pick(
                language,
                "Undo of run #{run}: {undone} {file} undone, {alone} left alone",
                "Annulation de l'exécution n° {run} : {undone} {file} {undone_word}, {alone} laissé(s) intact(s)",
            ),
            Self::UndoneOne => pick(language, "undone", "annulé"),
            Self::UndoneMany => pick(language, "undone", "annulés"),
            Self::UndoFailed => pick(
                language,
                "Undo failed: {message}",
                "L'annulation a échoué : {message}",
            ),
            Self::OutputLabel => pick(language, "Output", "Sortie"),
            Self::Copy => pick(language, "Copy", "Copier"),
            Self::Move => pick(language, "Move", "Déplacer"),
            Self::OrganizeInPlace => pick(language, "Organize in place", "Organiser sur place"),
            Self::MoveRejected => pick(
                language,
                "Move rejected to _rejected",
                "Déplacer les rejetés vers _rejected",
            ),
            Self::WriteSidecars => pick(
                language,
                "Write tags as XMP sidecars",
                "Écrire les tags en fichiers XMP",
            ),
            Self::InsideFolder => pick(language, "inside {path}", "dans {path}"),
            Self::NoFolderChosen => pick(language, "no folder chosen", "aucun dossier choisi"),
            Self::Target => pick(language, "Target", "Cible"),
            Self::ChooseFolder => pick(language, "Choose folder…", "Choisir un dossier…"),
            Self::Folders => pick(language, "Folders", "Dossiers"),
            Self::ExampleBase => pick(
                language,
                "Example: files go straight into the base folder",
                "Exemple : les fichiers vont directement dans le dossier de base",
            ),
            Self::ExamplePath => pick(language, "Example: {path}", "Exemple : {path}"),
            Self::MoreCount => pick(language, "and {count} more", "et {count} de plus"),
            Self::PlanningNow => pick(language, "Planning…", "Planification…"),
            Self::ReadingDates => pick(language, "Reading dates…", "Lecture des dates…"),
            Self::ChooseTargetPlan => pick(
                language,
                "Choose a target folder to see the plan.",
                "Choisissez un dossier de destination pour voir le plan.",
            ),
            Self::ToCopy => pick(language, "{count} to copy", "{count} à copier"),
            Self::ToMove => pick(language, "{count} to move", "{count} à déplacer"),
            Self::NothingToDo => pick(language, "nothing to do", "rien à faire"),
            Self::SidecarOne => pick(language, "sidecar", "fichier XMP"),
            Self::SidecarMany => pick(language, "sidecars", "fichiers XMP"),
            Self::SidecarsToWrite => pick(
                language,
                "{count} XMP {sidecar} to write",
                "{count} {sidecar} à écrire",
            ),
            Self::SkippedHeading => pick(language, "Skipped ({count})", "Ignorés ({count})"),
            Self::SidecarProblemsHeading => pick(
                language,
                "Sidecar problems ({count})",
                "Problèmes de sidecar ({count})",
            ),
            Self::Renamed => pick(language, "renamed", "renommé"),
            Self::CloseWithKey => pick(language, "Close ({key})", "Fermer ({key})"),
            Self::SourceFolderRoot => pick(language, "In source folder", "Dans le dossier source"),
            Self::TargetFolderRoot => pick(language, "In target folder", "Dans le dossier cible"),
            Self::InSourceFolder => pick(language, "In source folder:", "Dans le dossier source :"),
            Self::InTargetFolder => pick(language, "In target folder:", "Dans le dossier cible :"),
            Self::CannotCreate => pick(
                language,
                "cannot create {path}: {error}",
                "impossible de créer {path} : {error}",
            ),
            Self::RunStoppedUnexpectedly => pick(
                language,
                "the run stopped unexpectedly",
                "l'exécution s'est arrêtée de façon inattendue",
            ),
            Self::CloseWhileBusy => pick(
                language,
                "A run is in progress. Cancel it and wait for it to stop before closing.",
                "Une exécution est en cours. Annulez-la et attendez son arrêt avant de fermer.",
            ),
            Self::SettingsTitle => pick(language, "Settings", "Réglages"),
            Self::ThemeSetting => pick(language, "Theme", "Thème"),
            Self::ThemeSystem => pick(language, "System", "Système"),
            Self::ThemeLight => pick(language, "Light", "Clair"),
            Self::ThemeDark => pick(language, "Dark", "Sombre"),
            Self::DescSettings => pick(language, "Open the settings", "Ouvrir les réglages"),
            Self::DescSelectUp => pick(
                language,
                "Select the file above",
                "Sélectionner le fichier au-dessus",
            ),
            Self::DescSelectDown => pick(
                language,
                "Select the file below",
                "Sélectionner le fichier en dessous",
            ),
            Self::DescSelectPrevious => pick(
                language,
                "Select the previous file",
                "Sélectionner le fichier précédent",
            ),
            Self::DescSelectNext => pick(
                language,
                "Select the next file",
                "Sélectionner le fichier suivant",
            ),
            Self::DescExtendUp => pick(
                language,
                "Extend the file selection up",
                "Étendre la sélection de fichiers vers le haut",
            ),
            Self::DescExtendDown => pick(
                language,
                "Extend the file selection down",
                "Étendre la sélection de fichiers vers le bas",
            ),
            Self::DescExtendPrevious => pick(
                language,
                "Extend the file selection to the previous file",
                "Étendre la sélection de fichiers au fichier précédent",
            ),
            Self::DescExtendNext => pick(
                language,
                "Extend the file selection to the next file",
                "Étendre la sélection de fichiers au fichier suivant",
            ),
            Self::DescClearRating => pick(language, "Clear the rating", "Effacer la note"),
            Self::DescRateStars => pick(
                language,
                "Rate {stars} out of 5 stars",
                "Noter {stars} sur 5 étoiles",
            ),
            Self::DescRed => pick(
                language,
                "Set the label to red",
                "Définir l'étiquette en rouge",
            ),
            Self::DescYellow => pick(
                language,
                "Set the label to yellow",
                "Définir l'étiquette en jaune",
            ),
            Self::DescGreen => pick(
                language,
                "Set the label to green",
                "Définir l'étiquette en vert",
            ),
            Self::DescBlue => pick(
                language,
                "Set the label to blue",
                "Définir l'étiquette en bleu",
            ),
            Self::DescMenuKeys => pick(
                language,
                "In the folder menu: move between the choices and open one",
                "Dans le menu des dossiers : parcourir les choix et en ouvrir un",
            ),
            Self::DescSuggestions => pick(
                language,
                "Highlight a tag suggestion",
                "Surligner une suggestion de tag",
            ),
            Self::DescCursor => pick(
                language,
                "Move the cursor in the tag box",
                "Déplacer le curseur dans la zone de tag",
            ),
            Self::DescTagSelection => pick(
                language,
                "Select text in the tag box",
                "Sélectionner du texte dans la zone de tag",
            ),
            Self::DescTagSelectAll => pick(
                language,
                "Select all the text in the tag box",
                "Sélectionner tout le texte dans la zone de tag",
            ),
            Self::DescSettingsMove => pick(
                language,
                "In Settings: move between the settings",
                "Dans Réglages : passer d'un réglage à l'autre",
            ),
            Self::DescSettingsChoice => pick(
                language,
                "In Settings: change the theme",
                "Dans Réglages : changer le thème",
            ),
            Self::DescSettingsConfirm => pick(
                language,
                "In Settings: change the focused shortcut",
                "Dans Réglages : modifier le raccourci sélectionné",
            ),
            Self::DescSettingsReset => pick(
                language,
                "In Settings: reset the focused shortcut",
                "Dans Réglages : rétablir le raccourci sélectionné",
            ),
            Self::DoubleClick => pick(language, "Double-click", "Double-clic"),
            Self::NoKey => pick(language, "None", "Aucun"),
            Self::KeyOr => pick(language, "or", "ou"),
            Self::KeyShift => pick(language, "Shift", "Maj"),
            Self::KeyEnter => pick(language, "Enter", "Entrée"),
            Self::KeyEscape => pick(language, "Escape", "Échap"),
            Self::KeySpace => pick(language, "Space", "Espace"),
            Self::KeyBackspace => pick(language, "Backspace", "Retour arrière"),
            Self::KeyDelete => pick(language, "Delete", "Suppr"),
            Self::KeyInsert => pick(language, "Insert", "Inser"),
            Self::KeyUp => pick(language, "Up", "Haut"),
            Self::KeyDown => pick(language, "Down", "Bas"),
            Self::KeyLeft => pick(language, "Left", "Gauche"),
            Self::KeyRight => pick(language, "Right", "Droite"),
            Self::KeyHome => pick(language, "Home", "Début"),
            Self::KeyEnd => pick(language, "End", "Fin"),
            Self::KeyPageUp => pick(language, "Page Up", "Page préc."),
            Self::KeyPageDown => pick(language, "Page Down", "Page suiv."),
            Self::SettingsKeysHint => pick(
                language,
                "{move}: move. {change}: change the shortcut. {reset}: reset it.",
                "{move} : se déplacer. {change} : modifier le raccourci. {reset} : le rétablir.",
            ),
            Self::PressKey => pick(language, "Press a key", "Appuyez sur une touche"),
            Self::RecordingHint => pick(language, "{key}: cancel", "{key} : annuler"),
            Self::ResetShortcut => pick(language, "Reset", "Rétablir"),
            Self::ShowAllShortcuts => {
                pick(language, "View all shortcuts", "Voir tous les raccourcis")
            }
            Self::ResetAllShortcuts => pick(
                language,
                "Reset all shortcuts",
                "Rétablir tous les raccourcis",
            ),
            Self::ReplaceShortcut => pick(language, "Replace", "Remplacer"),
            Self::KeyIsUsed => pick(
                language,
                "{key} is already used by: {names}",
                "{key} est déjà utilisé par : {names}",
            ),
            Self::KeyIsFixed => pick(
                language,
                "{key} is a fixed key in {place} and cannot be reassigned",
                "{key} est une touche fixe dans {place} et ne peut pas être réattribuée",
            ),
            Self::PlaceMainWindow => pick(language, "the main window", "la fenêtre principale"),
            Self::PlaceTagBox => pick(language, "the tag box", "la zone de tag"),
            Self::PlaceFolderMenu => pick(language, "the folder menu", "le menu des dossiers"),
            Self::PlaceProcess => pick(language, "the Process panel", "le panneau Traitement"),
            Self::PlaceShortcutHelp => pick(language, "the shortcut help", "l'aide des raccourcis"),
            Self::PlaceSettings => pick(language, "the Settings screen", "l'écran Réglages"),
        }
    }
}

pub fn label_name(label: Label, language: Language) -> &'static str {
    match label {
        Label::None => Text::NoneLabel,
        Label::Red => Text::LabelRed,
        Label::Yellow => Text::LabelYellow,
        Label::Green => Text::LabelGreen,
        Label::Blue => Text::LabelBlue,
        Label::Purple => Text::LabelPurple,
    }
    .get(language)
}

pub fn kind_name(kind: FileKind, language: Language) -> &'static str {
    match kind {
        FileKind::Image => Text::KindImage,
        FileKind::Raw => Text::KindRaw,
        FileKind::Video => Text::KindVideo,
        FileKind::Other => Text::KindOther,
    }
    .get(language)
}

pub fn plural(count: usize, one: Text, many: Text, language: Language) -> &'static str {
    if count == 1 {
        one.get(language)
    } else {
        many.get(language)
    }
}

pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                let key = &after[..close];
                match values.iter().find(|(name, _)| *name == key) {
                    Some((_, value)) => out.push_str(value),
                    None => out.push_str(&rest[open..open + close + 2]),
                }
                rest = &after[close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: &[Text] = &[
        Text::SortBy,
        Text::ViewPhoto,
        Text::ProcessButton,
        Text::FileDetails,
        Text::ZoomFit,
        Text::PhotoPosition,
        Text::EarlierFiles,
        Text::LaterFiles,
        Text::WelcomeTitle,
        Text::WelcomeHint,
        Text::DescOpenPhoto,
        Text::NoFileSelected,
        Text::FilesSelected,
        Text::Decision,
        Text::Rating,
        Text::Label,
        Text::Tag,
        Text::Path,
        Text::Type,
        Text::Size,
        Text::Modified,
        Text::ModifiedUtc,
        Text::Created,
        Text::DecisionKeep,
        Text::DecisionReject,
        Text::DecisionUndecided,
        Text::Mixed,
        Text::NoneLabel,
        Text::FilterAll,
        Text::FilterAny,
        Text::FileOne,
        Text::FileMany,
        Text::ItemOne,
        Text::ItemMany,
        Text::SymlinkOne,
        Text::SymlinkMany,
        Text::Name,
        Text::Gps,
        Text::LabelRed,
        Text::LabelYellow,
        Text::LabelGreen,
        Text::LabelBlue,
        Text::LabelPurple,
        Text::SomeTag,
        Text::Scanning,
        Text::OpenFolderButton,
        Text::OpenFolder,
        Text::UnreadItems,
        Text::SkippedSymlinks,
        Text::Filter,
        Text::ClearFilters,
        Text::IncludeSubfolders,
        Text::RecentFolders,
        Text::NoRecentFolders,
        Text::FilesShown,
        Text::FolderPickerFailed,
        Text::TagNotAdded,
        Text::SaveEarlierFailed,
        Text::DecisionsNotLoaded,
        Text::SaveChangesFailed,
        Text::SaveSettingsFailed,
        Text::SettingsNotLoaded,
        Text::NoDataFolder,
        Text::ViewGrid,
        Text::ViewList,
        Text::Loading,
        Text::NoPreview,
        Text::PixelMismatch,
        Text::AddTagPlaceholder,
        Text::KindImage,
        Text::KindRaw,
        Text::KindVideo,
        Text::KindOther,
        Text::ShortcutsTitle,
        Text::ShortcutsClose,
        Text::SectionBrowse,
        Text::SectionView,
        Text::SectionDecide,
        Text::SectionGeneral,
        Text::DescUpDown,
        Text::DescLeftRight,
        Text::DescShiftUpDown,
        Text::DescShiftLeftRight,
        Text::DescSelectAll,
        Text::DescGrid,
        Text::DescFolderMenu,
        Text::DescOpen,
        Text::DescZoomActual,
        Text::DescFit,
        Text::DescZoomIn,
        Text::DescZoomOut,
        Text::DescKeep,
        Text::DescReject,
        Text::DescUndecided,
        Text::DescRating,
        Text::DescLabels,
        Text::DescPurple,
        Text::DescClearLabel,
        Text::DescFocusTag,
        Text::DescEnter,
        Text::DescHomeEnd,
        Text::DescBackspace,
        Text::DescClipboard,
        Text::DescProcess,
        Text::DescRunProcess,
        Text::DescUndo,
        Text::DescHelp,
        Text::DescEscape,
        Text::ProcessTitle,
        Text::PresetDateTag,
        Text::PresetDate,
        Text::PresetYmd,
        Text::PresetNone,
        Text::ChooseTargetPrompt,
        Text::RunCopy,
        Text::RunMove,
        Text::RunCopyAndMove,
        Text::RunSidecars,
        Text::OptionsLabel,
        Text::FolderToCreateOne,
        Text::FolderToCreateMany,
        Text::RenamedClashOne,
        Text::RenamedClashMany,
        Text::SidecarsMerged,
        Text::SkippedOne,
        Text::SkippedMany,
        Text::SidecarProblemOne,
        Text::SidecarProblemMany,
        Text::CancelButton,
        Text::UndoLastRun,
        Text::RunNumber,
        Text::NoDataFolderRun,
        Text::FilesMoved,
        Text::PlanRan,
        Text::RunProgress,
        Text::VerbCopying,
        Text::VerbMoving,
        Text::Starting,
        Text::PastCopiedOne,
        Text::PastCopiedMany,
        Text::PastMovedOne,
        Text::PastMovedMany,
        Text::WrittenOne,
        Text::WrittenMany,
        Text::FailedWord,
        Text::Cancelled,
        Text::RunFailed,
        Text::UndoingNow,
        Text::UndoDone,
        Text::UndoneOne,
        Text::UndoneMany,
        Text::UndoFailed,
        Text::OutputLabel,
        Text::Copy,
        Text::Move,
        Text::OrganizeInPlace,
        Text::MoveRejected,
        Text::WriteSidecars,
        Text::InsideFolder,
        Text::NoFolderChosen,
        Text::Target,
        Text::ChooseFolder,
        Text::Folders,
        Text::ExampleBase,
        Text::ExamplePath,
        Text::MoreCount,
        Text::PlanningNow,
        Text::ReadingDates,
        Text::ChooseTargetPlan,
        Text::ToCopy,
        Text::ToMove,
        Text::NothingToDo,
        Text::SidecarOne,
        Text::SidecarMany,
        Text::SidecarsToWrite,
        Text::SkippedHeading,
        Text::SidecarProblemsHeading,
        Text::Renamed,
        Text::CloseWithKey,
        Text::SourceFolderRoot,
        Text::TargetFolderRoot,
        Text::InSourceFolder,
        Text::InTargetFolder,
        Text::CannotCreate,
        Text::RunStoppedUnexpectedly,
        Text::CloseWhileBusy,
        Text::SettingsTitle,
        Text::ThemeSetting,
        Text::ThemeSystem,
        Text::ThemeLight,
        Text::ThemeDark,
        Text::DescSettings,
        Text::DescSelectUp,
        Text::DescSelectDown,
        Text::DescSelectPrevious,
        Text::DescSelectNext,
        Text::DescExtendUp,
        Text::DescExtendDown,
        Text::DescExtendPrevious,
        Text::DescExtendNext,
        Text::DescClearRating,
        Text::DescRateStars,
        Text::DescRed,
        Text::DescYellow,
        Text::DescGreen,
        Text::DescBlue,
        Text::DescMenuKeys,
        Text::DescSuggestions,
        Text::DescCursor,
        Text::DescTagSelection,
        Text::DescTagSelectAll,
        Text::DescSettingsMove,
        Text::DescSettingsChoice,
        Text::DescSettingsConfirm,
        Text::DescSettingsReset,
        Text::DoubleClick,
        Text::NoKey,
        Text::KeyOr,
        Text::KeyShift,
        Text::KeyEnter,
        Text::KeyEscape,
        Text::KeySpace,
        Text::KeyBackspace,
        Text::KeyDelete,
        Text::KeyInsert,
        Text::KeyUp,
        Text::KeyDown,
        Text::KeyLeft,
        Text::KeyRight,
        Text::KeyHome,
        Text::KeyEnd,
        Text::KeyPageUp,
        Text::KeyPageDown,
        Text::SettingsKeysHint,
        Text::PressKey,
        Text::RecordingHint,
        Text::ResetShortcut,
        Text::ResetAllShortcuts,
        Text::ShowAllShortcuts,
        Text::ReplaceShortcut,
        Text::KeyIsUsed,
        Text::KeyIsFixed,
        Text::PlaceMainWindow,
        Text::PlaceTagBox,
        Text::PlaceFolderMenu,
        Text::PlaceProcess,
        Text::PlaceShortcutHelp,
        Text::PlaceSettings,
    ];

    const SAME_WORD_IN_BOTH: &[Text] = &[
        Text::ViewPhoto,
        Text::OptionsLabel,
        Text::Tag,
        Text::Type,
        Text::Gps,
        Text::KindImage,
        Text::KindRaw,
    ];

    #[test]
    fn from_locale_detects_french() {
        assert_eq!(Language::from_locale("fr_FR.UTF-8"), Language::Fr);
        assert_eq!(Language::from_locale("fr"), Language::Fr);
        assert_eq!(Language::from_locale("FR_ca"), Language::Fr);
    }

    #[test]
    fn from_locale_defaults_to_english() {
        assert_eq!(Language::from_locale("en_US"), Language::En);
        assert_eq!(Language::from_locale(""), Language::En);
        assert_eq!(Language::from_locale("C"), Language::En);
        assert_eq!(Language::from_locale("POSIX"), Language::En);
        assert_eq!(Language::from_locale("de_DE.UTF-8"), Language::En);
    }

    #[test]
    fn every_text_has_english_and_french() {
        for text in ALL {
            let english = text.get(Language::En);
            let french = text.get(Language::Fr);
            assert!(!english.is_empty(), "{text:?} has no English text");
            assert!(!french.is_empty(), "{text:?} has no French text");
            if SAME_WORD_IN_BOTH.contains(text) {
                assert_eq!(english, french, "{text:?} is listed as the same word");
            } else {
                assert_ne!(
                    english, french,
                    "{text:?} has the same text in both languages"
                );
            }
        }
    }

    #[test]
    fn plural_picks_by_count() {
        assert_eq!(
            plural(1, Text::FileOne, Text::FileMany, Language::En),
            "file"
        );
        assert_eq!(
            plural(0, Text::FileOne, Text::FileMany, Language::En),
            "files"
        );
        assert_eq!(
            plural(2, Text::FileOne, Text::FileMany, Language::Fr),
            "fichiers"
        );
    }

    #[test]
    fn fill_replaces_named_values() {
        let text = fill(
            "{shown} of {total} files",
            &[("shown", "3"), ("total", "10")],
        );
        assert_eq!(text, "3 of 10 files");
        assert_eq!(fill("no keys", &[("unused", "x")]), "no keys");
    }
}
