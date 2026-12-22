use std::path::PathBuf;

use super::JournalError;
use crate::hash::QuickHash;
use crate::plan::OpKind;

macro_rules! text_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }

            pub fn parse(text: &str) -> Result<Self, JournalError> {
                match text {
                    $($text => Ok(Self::$variant),)+
                    other => Err(JournalError::Corrupt(format!(
                        "unknown {} {other:?}",
                        stringify!($name)
                    ))),
                }
            }
        }
    };
}

text_enum!(RunState {
    Running => "running",
    Finished => "finished",
    Cancelled => "cancelled",
    Undone => "undone",
    PartlyUndone => "partly_undone",
});

text_enum!(OpState {
    Planned => "planned",
    Started => "started",
    Created => "created",
    Done => "done",
    Failed => "failed",
    Skipped => "skipped",
    Undone => "undone",
    UndoFailed => "undo_failed",
});

text_enum!(JournalKind {
    Copy => "copy",
    Move => "move",
    Mkdir => "mkdir",
    Sidecar => "sidecar",
    SidecarMove => "sidecar_move",
});

impl From<OpKind> for JournalKind {
    fn from(kind: OpKind) -> Self {
        match kind {
            OpKind::Copy => Self::Copy,
            OpKind::Move => Self::Move,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalOp {
    pub id: i64,
    pub run_id: i64,
    pub seq: i64,
    pub kind: JournalKind,
    pub source: Option<PathBuf>,
    pub destination: PathBuf,
    pub state: OpState,
    pub size: Option<u64>,
    pub hash: Option<QuickHash>,
    pub error: Option<String>,
}
