use chrono_vt::{CellSnapshot, GridSnapshot};

#[derive(Debug, Clone)]
pub struct RenderCell {
    pub ch: char,
    pub fg: [u8; 4],
    pub bg: [u8; 4],
    pub bold: bool,
}

#[derive(Debug, Clone)]
pub struct RenderRow {
    pub cells: Vec<RenderCell>,
}

pub struct TerminalRenderer {
    pub cell_width: f32,
    pub cell_height: f32,
    pub font_size: f32,
}

impl Default for TerminalRenderer {
    fn default() -> Self {
        Self {
            cell_width: 8.0,
            cell_height: 16.0,
            font_size: 14.0,
        }
    }
}

impl TerminalRenderer {
    pub fn new(font_size: f32) -> Self {
        Self {
            cell_width: font_size * 0.6,
            cell_height: font_size * 1.2,
            font_size,
        }
    }

    pub fn snapshot_to_rows(&self, snapshot: &GridSnapshot) -> Vec<RenderRow> {
        snapshot
            .rows
            .iter()
            .map(|row| RenderRow {
                cells: row
                    .cells
                    .iter()
                    .map(|c| self.cell_to_render(c))
                    .collect(),
            })
            .collect()
    }

    fn cell_to_render(&self, cell: &CellSnapshot) -> RenderCell {
        let fg = color_from_u32(cell.fg);
        let bg = color_from_u32(cell.bg);
        let ch = cell.text.chars().next().unwrap_or(' ');
        RenderCell {
            ch,
            fg,
            bg,
            bold: cell.bold,
        }
    }

    pub fn lines_to_display(&self, lines: &[String], cols: usize) -> Vec<RenderRow> {
        lines
            .iter()
            .map(|line| {
                let mut cells = Vec::with_capacity(cols);
                for (i, ch) in line.chars().chain(std::iter::repeat(' ')).take(cols).enumerate() {
                    let _ = i;
                    cells.push(RenderCell {
                        ch,
                        fg: [220, 220, 220, 255],
                        bg: [30, 30, 30, 255],
                        bold: false,
                    });
                }
                RenderRow { cells }
            })
            .collect()
    }

    pub fn content_height(&self, row_count: usize) -> f32 {
        row_count as f32 * self.cell_height
    }
}

fn color_from_u32(value: u32) -> [u8; 4] {
    [
        ((value >> 16) & 0xFF) as u8,
        ((value >> 8) & 0xFF) as u8,
        (value & 0xFF) as u8,
        255,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_content_height() {
        let renderer = TerminalRenderer::default();
        assert_eq!(renderer.content_height(10), 160.0);
    }
}
