use chrono_core::Block;
use chrono_config::ThemeTokens;
use floem::prelude::*;
use floem::views::{Decorators, LabelCustomStyle};

use crate::ansi_output::{colored_output_from_bytes, colored_output_view};
use crate::clipboard::copy_to_clipboard;
use crate::theme::{block_header_style, input_style, parse_color};

const MAX_DISPLAY_LINES: usize = 80;

#[derive(Clone)]
pub struct BlockItem {
    pub block: Block,
}

pub fn block_list_view(
    blocks: RwSignal<Vec<BlockItem>>,
    tokens: ThemeTokens,
    input: RwSignal<String>,
    scroll_to_bottom: RwSignal<u32>,
) -> impl IntoView {
    scroll(
        dyn_stack(
            move || blocks.get(),
            |item| item.block.id.to_string(),
            move |item| {
                let block = item.block.clone();
                let cmd_label = block.command.clone();
                let cmd_copy = block.command.clone();
                let cmd_rerun = block.command.clone();
                let output_copy = block.output.as_text();
                let output_bytes = block.output.data.clone();
                let output_lines = block.output.line_count();
                let has_visible_output = block.output.has_visible_text();
                let colored_output = colored_output_from_bytes(
                    &output_bytes,
                    &tokens.foreground,
                    &tokens.background,
                    MAX_DISPLAY_LINES,
                );
                let exit = block
                    .exit_code
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "...".into());
                let duration = block
                    .duration_ms()
                    .map(|d| format!("{d}ms"))
                    .unwrap_or_default();
                let tokens = tokens.clone();
                let fg = parse_color(&tokens.foreground);

                v_stack((
                    h_stack((
                        label(move || format!("$ {}", cmd_label))
                            .style(move |s| {
                                s.apply(LabelCustomStyle::new().selectable(true).style())
                                    .flex_grow(1.0)
                                    .color(fg)
                            }),
                        label(move || format!("[{exit}] {duration} · {output_lines} lines"))
                            .style(move |s| s.font_size(11.0).color(fg)),
                        button("Copy cmd")
                            .action(move || copy_to_clipboard(&cmd_copy))
                            .style(|s| s.padding_horiz(6.0).margin_left(4.0)),
                        button("Copy out")
                            .action(move || copy_to_clipboard(&output_copy))
                            .style(|s| s.padding_horiz(6.0).margin_left(4.0)),
                        button("Rerun")
                            .action(move || input.set(cmd_rerun.clone()))
                            .style(|s| s.padding_horiz(6.0).margin_left(4.0)),
                    ))
                    .style(move |_s| block_header_style(&tokens)),
                    if has_visible_output {
                        if let Some(output) = colored_output {
                            colored_output_view(output).into_any()
                        } else {
                            label(|| "(no output)".to_string())
                                .style(move |s| {
                                    s.font_family("monospace".to_string())
                                        .padding(8.0)
                                        .width_full()
                                        .color(fg)
                                })
                                .into_any()
                        }
                    } else {
                        label(|| "(no output)".to_string())
                            .style(move |s| {
                                s.font_family("monospace".to_string())
                                    .padding(8.0)
                                    .width_full()
                                    .color(fg)
                            })
                            .into_any()
                    },
                ))
                .style(|s| s.margin_bottom(8.0).width_full().flex_shrink(0.0))
            },
        )
        .style(|s| s.flex_col().width_full()),
    )
    .scroll_to_percent(move || {
        let _ = scroll_to_bottom.get();
        100.0
    })
    .style(|s| {
        s.width_full()
            .height_full()
            .flex_grow(1.0)
            .flex_basis(0.0)
            .min_height(0.0)
    })
}

pub fn terminal_output_view(lines: RwSignal<Vec<String>>, tokens: ThemeTokens) -> impl IntoView {
    let fg = parse_color(&tokens.foreground);
    let bg = parse_color(&tokens.background);
    scroll(
        dyn_stack(
            move || lines.get(),
            |line| line.clone(),
            move |line| {
                label(move || line.clone()).style(move |s| {
                    s.font_family("monospace".to_string())
                        .font_size(13.0)
                        .color(fg)
                        .width_full()
                })
            },
        )
        .style(|s| s.flex_col().width_full().padding(8.0)),
    )
    .style(move |s| {
        s.width_full()
            .height_full()
            .flex_grow(1.0)
            .flex_basis(0.0)
            .min_height(0.0)
            .background(bg)
    })
}

pub fn search_bar(
    query: RwSignal<String>,
    tokens: ThemeTokens,
    on_search: impl Fn() + 'static,
) -> impl IntoView {
    h_stack((
        text_input(query)
            .placeholder("Search blocks...")
            .style(move |_s| input_style(&tokens).flex_grow(1.0)),
        button("Search").action(move || on_search()),
    ))
    .style(|s| s.width_full().padding(8.0).flex_shrink(0.0))
}
