use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::ids::{BlockId, PaneId, SessionId, TabId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlockStatus {
    Prompt,
    InputReady,
    Running,
    Finished,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockOutput {
    pub format: OutputFormat,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutputFormat {
    Ansi,
    CellsV1,
}

impl BlockOutput {
    pub fn ansi(data: Vec<u8>) -> Self {
        Self {
            format: OutputFormat::Ansi,
            data,
        }
    }

    pub fn as_text(&self) -> String {
        let raw = String::from_utf8_lossy(&self.data);
        strip_ansi_escapes::strip_str(&raw)
    }

    pub fn has_visible_text(&self) -> bool {
        !self.as_text().trim().is_empty()
    }

    pub fn line_count(&self) -> usize {
        let text = self.as_text();
        let trimmed = text.trim();
        if trimmed.is_empty() {
            0
        } else {
            trimmed.lines().count()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Block {
    pub id: BlockId,
    pub command: String,
    pub cwd: PathBuf,
    pub shell: String,
    pub exit_code: Option<i32>,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub output: BlockOutput,
    pub status: BlockStatus,
}

impl Block {
    pub fn new(shell: impl Into<String>, cwd: impl Into<PathBuf>) -> Self {
        Self {
            id: BlockId::new(),
            command: String::new(),
            cwd: cwd.into(),
            shell: shell.into(),
            exit_code: None,
            started_at: Utc::now(),
            finished_at: None,
            output: BlockOutput::ansi(Vec::new()),
            status: BlockStatus::Prompt,
        }
    }

    pub fn duration_ms(&self) -> Option<i64> {
        self.finished_at.map(|end| (end - self.started_at).num_milliseconds())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: SessionId,
    pub shell: String,
    pub cwd: PathBuf,
    pub blocks: Vec<BlockId>,
    pub active_block: Option<BlockId>,
}

impl Session {
    pub fn new(shell: impl Into<String>, cwd: impl Into<PathBuf>) -> Self {
        Self {
            id: SessionId::new(),
            shell: shell.into(),
            cwd: cwd.into(),
            blocks: Vec::new(),
            active_block: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pane {
    pub id: PaneId,
    pub session_id: SessionId,
    pub title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SplitDirection {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SplitNode {
    Leaf(PaneId),
    Split {
        direction: SplitDirection,
        ratio: f32,
        first: Box<SplitNode>,
        second: Box<SplitNode>,
    },
}

impl SplitNode {
    pub fn leaf(pane_id: PaneId) -> Self {
        Self::Leaf(pane_id)
    }

    pub fn split(
        direction: SplitDirection,
        ratio: f32,
        first: SplitNode,
        second: SplitNode,
    ) -> Self {
        Self::Split {
            direction,
            ratio,
            first: Box::new(first),
            second: Box::new(second),
        }
    }

    pub fn pane_ids(&self) -> Vec<PaneId> {
        match self {
            Self::Leaf(id) => vec![*id],
            Self::Split { first, second, .. } => {
                let mut ids = first.pane_ids();
                ids.extend(second.pane_ids());
                ids
            }
        }
    }

    pub fn replace_pane(&mut self, old: PaneId, new: PaneId) {
        match self {
            Self::Leaf(id) if *id == old => *id = new,
            Self::Split { first, second, .. } => {
                first.replace_pane(old, new);
                second.replace_pane(old, new);
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tab {
    pub id: TabId,
    pub title: String,
    pub root: SplitNode,
    pub active_pane: PaneId,
}

impl Tab {
    pub fn new(title: impl Into<String>, root_pane: PaneId) -> Self {
        Self {
            id: TabId::new(),
            title: title.into(),
            root: SplitNode::leaf(root_pane),
            active_pane: root_pane,
        }
    }
}
