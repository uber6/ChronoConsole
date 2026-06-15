use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CellSnapshot {
    pub text: String,
    pub fg: u32,
    pub bg: u32,
    pub bold: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RowSnapshot {
    pub cells: Vec<CellSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GridSnapshot {
    pub cols: usize,
    pub rows: Vec<RowSnapshot>,
}

struct TermSize {
    cols: usize,
    rows: usize,
}

impl Dimensions for TermSize {
    fn columns(&self) -> usize {
        self.cols
    }

    fn screen_lines(&self) -> usize {
        self.rows
    }

    fn total_lines(&self) -> usize {
        self.rows
    }
}

pub struct TermGrid {
    term: Term<VoidListener>,
    parser: ansi::Processor,
    cols: usize,
    rows: usize,
}

impl TermGrid {
    pub fn new(cols: usize, rows: usize) -> Self {
        let size = TermSize { cols, rows };
        let term = Term::new(Config::default(), &size, VoidListener);
        Self {
            term,
            parser: ansi::Processor::new(),
            cols,
            rows,
        }
    }

    pub fn process_bytes(&mut self, data: &[u8]) {
        for byte in data {
            self.parser.advance(&mut self.term, *byte);
        }
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        if cols == self.cols && rows == self.rows {
            return;
        }
        self.cols = cols;
        self.rows = rows;
        let size = TermSize { cols, rows };
        self.term.resize(size);
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn snapshot(&self) -> GridSnapshot {
        let mut rows = Vec::new();
        let screen = self.term.screen_lines();

        for line_idx in 0..screen {
            let line = Line(line_idx as i32);
            let mut cells = Vec::new();
            for col in 0..self.cols {
                let cell = &self.term.grid()[line][Column(col)];
                cells.push(CellSnapshot {
                    text: cell.c.to_string(),
                    fg: color_to_u32(&cell.fg),
                    bg: color_to_u32(&cell.bg),
                    bold: cell.flags.contains(alacritty_terminal::term::cell::Flags::BOLD),
                });
            }
            rows.push(RowSnapshot { cells });
        }

        GridSnapshot {
            cols: self.cols,
            rows,
        }
    }

    pub fn visible_lines(&self, max_rows: usize) -> Vec<String> {
        let screen = self.term.screen_lines();
        let count = max_rows.min(screen);
        let mut lines = Vec::with_capacity(count);

        for line_idx in 0..count {
            let line = Line(line_idx as i32);
            let mut text = String::new();
            for col in 0..self.cols {
                let cell = &self.term.grid()[line][Column(col)];
                let c = cell.c;
                if c != ' ' || !text.is_empty() {
                    text.push(c);
                }
            }
            lines.push(text.trim_end().to_string());
        }
        lines
    }

    pub fn cursor_line(&self) -> usize {
        self.term.grid().cursor.point.line.0 as usize
    }

    pub fn is_alternate_screen(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }
}

fn color_to_u32(color: &ansi::Color) -> u32 {
    match color {
        ansi::Color::Named(named) => *named as u32,
        ansi::Color::Spec(rgb) => {
            ((rgb.r as u32) << 16) | ((rgb.g as u32) << 8) | (rgb.b as u32)
        }
        ansi::Color::Indexed(idx) => *idx as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processes_simple_output() {
        let mut grid = TermGrid::new(80, 24);
        grid.process_bytes(b"hello world\r\n");
        let lines = grid.visible_lines(24);
        assert!(lines.iter().any(|l| l.contains("hello world")));
    }

    #[test]
    fn handles_resize() {
        let mut grid = TermGrid::new(80, 24);
        grid.resize(120, 40);
        assert_eq!(grid.cols(), 120);
        assert_eq!(grid.rows(), 40);
    }

    #[test]
    fn visible_lines_survives_large_scrollback() {
        let mut grid = TermGrid::new(80, 24);
        for i in 0..300 {
            grid.process_bytes(format!("line-{i}\r\n").as_bytes());
        }
        let lines = grid.visible_lines(24);
        assert_eq!(lines.len(), 24);
        assert!(lines.iter().any(|l| l.contains("line-")));
    }
}
