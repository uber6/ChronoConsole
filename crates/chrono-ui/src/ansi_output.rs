use std::ops::Range;

use chrono_vt::{CellSnapshot, RowSnapshot, TermGrid};
use floem::prelude::*;
use floem::peniko::Color;
use floem::text::{Attrs, AttrsList, AttrsOwned, FamilyOwned, TextLayout, Weight};
use floem::style::CustomStylable;
use floem::views::{Decorators, LabelCustomStyle};

use crate::theme::parse_color;

const ANSI_COLS: usize = 320;
/// Scroll when rendered output is wider than a typical pane.
const HORIZONTAL_SCROLL_WIDTH_PX: f32 = 720.0;

#[derive(Clone)]
pub struct ColoredOutput {
    pub plain: String,
    pub rich_text: String,
    pub rich_spans: Vec<(Range<usize>, AttrsOwned)>,
    pub fg: Color,
    pub needs_horizontal_scroll: bool,
    pub is_monochrome: bool,
}

pub fn colored_output_from_bytes(
    data: &[u8],
    default_fg_hex: &str,
    default_bg_hex: &str,
    max_lines: usize,
) -> Option<ColoredOutput> {
    if data.is_empty() {
        return None;
    }

    let default_fg = parse_color(default_fg_hex);
    let default_bg = parse_color(default_bg_hex);
    let estimated_lines = data.iter().filter(|&&b| b == b'\n').count().max(1);
    let grid_rows = estimated_lines.saturating_add(4).min(max_lines.saturating_add(4));
    let mut grid = TermGrid::new(ANSI_COLS, grid_rows.max(8));
    grid.process_bytes(data);

    let snap = grid.snapshot();
    let mut rows: Vec<RowSnapshot> = snap
        .rows
        .into_iter()
        .map(trim_row)
        .filter(|row| !row_is_blank(row))
        .collect();

    if rows.is_empty() {
        return None;
    }

    let truncated = rows.len() > max_lines;
    let hidden = rows.len().saturating_sub(max_lines);
    if truncated {
        rows.truncate(max_lines);
    }

    let mut plain = String::new();
    let mut rich_text = String::new();
    let mut rich_spans = Vec::new();

    for (idx, row) in rows.iter().enumerate() {
        if idx > 0 {
            plain.push('\n');
            rich_text.push('\n');
        }
        append_row_to_plain(row, &mut plain);
        let line_start_rich = rich_text.len();
        let mut line_spans = Vec::new();
        append_row_to_rich(
            row,
            &mut rich_text,
            &mut line_spans,
            default_fg,
            default_bg,
        );
        for (range, attrs) in line_spans {
            rich_spans.push((
                (line_start_rich + range.start)..(line_start_rich + range.end),
                attrs,
            ));
        }
    }

    if truncated {
        let suffix = format!("\n\n… {hidden} more lines (Copy out for full output)");
        let start = rich_text.len();
        plain.push_str(&suffix);
        rich_text.push_str(&suffix);
        rich_spans.push((
            start..rich_text.len(),
            default_monospace_attrs_owned(default_fg),
        ));
    }

    if plain.trim().is_empty() {
        return None;
    }

    let content_width_px = if cfg!(test) {
        plain.lines().map(|l| l.len()).max().unwrap_or(0) as f32 * 7.8
    } else {
        rich_text_layout(&rich_text, &rich_spans).size().width as f32
    };
    let is_monochrome = !has_ansi_sequences(data);
    let needs_horizontal_scroll = content_width_px > HORIZONTAL_SCROLL_WIDTH_PX;

    Some(ColoredOutput {
        plain,
        rich_text,
        rich_spans,
        fg: default_fg,
        needs_horizontal_scroll,
        is_monochrome,
    })
}

fn rich_text_layout(text: &str, spans: &[(Range<usize>, AttrsOwned)]) -> TextLayout {
    let mut layout = TextLayout::new();
    let default = spans
        .first()
        .map(|(_, attrs)| attrs.as_attrs())
        .unwrap_or_else(|| Attrs::new());
    let mut attrs_list = AttrsList::new(default);
    for (range, attrs) in spans {
        attrs_list.add_span(range.clone(), attrs.as_attrs());
    }
    layout.set_text(text, attrs_list);
    layout
}

fn has_ansi_sequences(data: &[u8]) -> bool {
    data.windows(2).any(|w| w[0] == 0x1b && w[1] == b'[')
}

fn output_text_style(s: floem::style::Style) -> floem::style::Style {
    s.text_clip()
        .font_family("monospace".to_string())
        .font_size(13.0)
        .line_height(1.35)
        .padding(8.0)
}

pub fn colored_output_view(output: ColoredOutput) -> impl IntoView {
    let plain = output.plain;
    let rich_body = output.rich_text;
    let rich_spans = output.rich_spans;
    let fg = output.fg;
    let needs_horizontal_scroll = output.needs_horizontal_scroll;
    let is_monochrome = output.is_monochrome;

    // No overlay: bold ANSI glyphs and plain labels measure differently and
    // produced ghost text. Colored output uses rich_text only; plain output
    // uses a single selectable label.
    let content: floem::AnyView = if is_monochrome {
        label(move || plain.clone())
            .style(move |s| {
                output_text_style(
                    s.apply(LabelCustomStyle::new().selectable(true).style())
                        .color(fg),
                )
            })
            .into_any()
    } else {
        rich_text(move || rich_text_layout(&rich_body, &rich_spans))
            .style(|s| output_text_style(s))
            .into_any()
    };

    if needs_horizontal_scroll {
        scroll(content)
            .custom_style(|s| s.hide_bars(true).shrink_to_fit())
            .style(|s| s.width_full())
            .into_any()
    } else {
        content
    }
}

fn trim_row(mut row: RowSnapshot) -> RowSnapshot {
    while row.cells.last().is_some_and(|c| c.text.chars().all(|ch| ch == ' ')) {
        row.cells.pop();
    }
    row
}

fn row_is_blank(row: &RowSnapshot) -> bool {
    row.cells
        .iter()
        .all(|c| c.text.chars().all(|ch| ch == ' ' || ch == '\0'))
}

fn append_row_to_plain(row: &RowSnapshot, plain: &mut String) {
    for cell in &row.cells {
        for ch in cell.text.chars() {
            if ch != '\0' {
                plain.push(ch);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct StyleKey {
    fg: u32,
    bold: bool,
}

fn append_row_to_rich(
    row: &RowSnapshot,
    text: &mut String,
    spans: &mut Vec<(Range<usize>, AttrsOwned)>,
    default_fg: Color,
    default_bg: Color,
) {
    if row.cells.is_empty() {
        return;
    }

    let row_offset = text.len();
    let mut span_start = row_offset;
    let mut current_key = style_key(&row.cells[0]);

    for cell in &row.cells {
        let key = style_key(cell);
        if key != current_key && text.len() > span_start {
            spans.push((
                (span_start - row_offset)..(text.len() - row_offset),
                attrs_for_key(current_key, default_fg, default_bg),
            ));
            span_start = text.len();
            current_key = key;
        }
        for ch in cell.text.chars() {
            if ch != '\0' {
                text.push(ch);
            }
        }
    }

    if text.len() > span_start {
        spans.push((
            (span_start - row_offset)..(text.len() - row_offset),
            attrs_for_key(current_key, default_fg, default_bg),
        ));
    }
}

fn style_key(cell: &CellSnapshot) -> StyleKey {
    StyleKey {
        fg: cell.fg,
        bold: cell.bold,
    }
}

fn monospace_family() -> Vec<FamilyOwned> {
    FamilyOwned::parse_list("monospace").collect()
}

fn default_monospace_attrs_owned(color: Color) -> AttrsOwned {
    let family = monospace_family();
    AttrsOwned::new(Attrs::new().color(color).family(&family))
}

fn attrs_for_key(key: StyleKey, default_fg: Color, default_bg: Color) -> AttrsOwned {
    let family = monospace_family();
    let mut attrs = Attrs::new()
        .color(ansi_u32_to_color(key.fg, default_fg, default_bg))
        .family(&family);
    if key.bold {
        attrs = attrs.weight(Weight::BOLD);
    }
    AttrsOwned::new(attrs)
}

fn ansi_u32_to_color(value: u32, default_fg: Color, default_bg: Color) -> Color {
    if value > 0x00FF_FFFF {
        return default_fg;
    }
    if value >= 0x010000 {
        let r = ((value >> 16) & 0xFF) as u8;
        let g = ((value >> 8) & 0xFF) as u8;
        let b = (value & 0xFF) as u8;
        return Color::rgb8(r, g, b);
    }

    match value {
        256 | 262 | 263 => default_fg,
        257 => default_bg,
        idx => xterm_color(idx as u8),
    }
}

fn xterm_color(index: u8) -> Color {
    match index {
        0 => Color::rgb8(0, 0, 0),
        1 => Color::rgb8(205, 49, 49),
        2 => Color::rgb8(13, 188, 121),
        3 => Color::rgb8(229, 229, 16),
        4 => Color::rgb8(36, 114, 200),
        5 => Color::rgb8(188, 63, 188),
        6 => Color::rgb8(17, 168, 205),
        7 => Color::rgb8(229, 229, 229),
        8 => Color::rgb8(102, 102, 102),
        9 => Color::rgb8(241, 76, 76),
        10 => Color::rgb8(35, 209, 139),
        11 => Color::rgb8(245, 245, 67),
        12 => Color::rgb8(59, 142, 234),
        13 => Color::rgb8(214, 112, 214),
        14 => Color::rgb8(41, 184, 219),
        15 => Color::rgb8(255, 255, 255),
        16..=231 => {
            let idx = index - 16;
            let r = idx / 36;
            let g = (idx / 6) % 6;
            let b = idx % 6;
            let channel = |c: u8| if c == 0 { 0 } else { 55 + c * 40 };
            Color::rgb8(channel(r), channel(g), channel(b))
        }
        232..=255 => {
            let gray = 8 + (index - 232) * 10;
            Color::rgb8(gray, gray, gray)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_colored_ls_style_output() {
        let bytes = b"\x1b[1;34mdirectory\x1b[0m normal\n";
        let out = colored_output_from_bytes(bytes, "#d4d4d4", "#1e1e1e", 80).expect("output");
        assert!(out.plain.contains("directory"));
        assert!(!out.is_monochrome);
        assert!(out.rich_spans.len() >= 2);
    }

    #[test]
    fn splits_multiline_output() {
        let bytes = b"short\n\x1b[31mlong-line-with-color\x1b[0m\n";
        let out = colored_output_from_bytes(bytes, "#d4d4d4", "#1e1e1e", 80).expect("output");
        assert!(out.plain.contains("short"));
        assert!(out.plain.contains("long-line-with-color"));
        assert_eq!(out.plain.matches('\n').count(), 1);
    }

    #[test]
    fn plain_echo_is_monochrome() {
        let bytes = b"hello world\n";
        let out = colored_output_from_bytes(bytes, "#d4d4d4", "#1e1e1e", 80).expect("output");
        assert!(out.is_monochrome);
    }

    #[test]
    fn ls_color_is_not_monochrome() {
        let bytes = b"\x1b[1;34mdirectory\x1b[0m\n";
        let out = colored_output_from_bytes(bytes, "#d4d4d4", "#1e1e1e", 80).expect("output");
        assert!(!out.is_monochrome);
    }
}
