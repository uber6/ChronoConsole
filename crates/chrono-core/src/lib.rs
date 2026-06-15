pub mod error;
pub mod ids;
pub mod types;

pub use error::{ChronoError, Result};
pub use ids::{BlockId, PaneId, SessionId, TabId};
pub use types::{Block, BlockOutput, BlockStatus, OutputFormat, Pane, Session, SplitDirection, SplitNode, Tab};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_text_strips_ansi() {
        let output = BlockOutput::ansi(b"\x1b[1;32mhello\x1b[0m world\n".to_vec());
        assert_eq!(output.as_text(), "hello world\n");
    }

    #[test]
    fn empty_stripped_output_has_zero_lines() {
        let output = BlockOutput::ansi(b"\x1b[0m\x1b[J".to_vec());
        assert!(!output.has_visible_text());
        assert_eq!(output.line_count(), 0);
    }
}
