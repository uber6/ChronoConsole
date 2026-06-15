use chrono_config::ThemeTokens;
use floem::prelude::*;
use floem::style::Style;

pub fn parse_color(hex: &str) -> Color {
    let hex = hex.trim_start_matches('#');
    if hex.len() == 6 {
        let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(0);
        let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(0);
        let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(0);
        Color::rgb8(r, g, b)
    } else {
        Color::rgb8(30, 30, 30)
    }
}

pub fn block_header_style(tokens: &ThemeTokens) -> Style {
    Style::new()
        .background(parse_color(&tokens.block_header))
        .border_bottom(1.0)
        .border_color(parse_color(&tokens.block_border))
        .padding(8.0)
}

pub fn input_style(tokens: &ThemeTokens) -> Style {
    Style::new()
        .background(parse_color(&tokens.input_background))
        .color(parse_color(&tokens.foreground))
        .border_top(1.0)
        .border_color(parse_color(&tokens.block_border))
        .padding(8.0)
}
