use std::path::PathBuf;
use std::time::Duration;

use chrono_config::ThemeTokens;
use floem::action::{add_overlay, exec_after, remove_overlay};
use floem::event::{Event, EventListener};
use floem::keyboard::{Key, NamedKey};
use floem::kurbo::Point;
use floem::prelude::*;
use floem::reactive::create_effect;
use floem::views::Decorators;
use floem::ViewId;

use crate::path_completion::{
    apply_completion_with_prefix, candidates_for_input, CompletionItem, TokenSpan,
};
use crate::theme::{input_style, parse_color};

#[derive(Clone, Default)]
struct CompletionState {
    open: bool,
    items: Vec<CompletionItem>,
    selected: Option<usize>,
    command_prefix: String,
    quoted: bool,
    token_start: usize,
    token_end: usize,
}

const POPUP_ROW_HEIGHT: f64 = 18.0;
const POPUP_VIEWPORT_HEIGHT: f64 = 120.0;

fn popup_content_height(item_count: usize) -> f64 {
    let rows = item_count.max(1) as f64;
    (rows * POPUP_ROW_HEIGHT + 2.0).min(POPUP_VIEWPORT_HEIGHT)
}

fn popup_scroll_y(selected: usize, item_count: usize) -> f64 {
    if item_count == 0 {
        return 0.0;
    }
    let viewport = popup_content_height(item_count);
    let total = item_count as f64 * POPUP_ROW_HEIGHT;
    let max_scroll = (total - viewport).max(0.0);
    if max_scroll <= 0.0 {
        return 0.0;
    }
    let selected_top = selected as f64 * POPUP_ROW_HEIGHT;
    (selected_top - viewport / 2.0 + POPUP_ROW_HEIGHT / 2.0).clamp(0.0, max_scroll)
}

fn refresh_input_display(input: RwSignal<String>, input_view_id: RwSignal<Option<ViewId>>, value: String) {
    input.set(String::new());
    input.set(value);
    if let Some(id) = input_view_id.get_untracked() {
        id.request_layout();
        id.request_paint();
        id.request_focus();
    }
}

fn set_completion_open(completion_open: RwSignal<bool>, open: bool) {
    completion_open.set(open);
}

fn open_completion(
    input: RwSignal<String>,
    completion: RwSignal<CompletionState>,
    completion_open: RwSignal<bool>,
    span: TokenSpan,
    items: Vec<CompletionItem>,
    preserve_selection: bool,
) {
    let text = input.get_untracked();
    let command_prefix = text.get(..span.start).unwrap_or("").to_string();
    let quoted = span.start > 0 && text.as_bytes().get(span.start - 1) == Some(&b'"');
    let selected = if preserve_selection {
        let prev = completion.get_untracked();
        prev.selected.and_then(|i| (i < items.len()).then_some(i))
    } else {
        None
    };
    completion.set(CompletionState {
        open: true,
        items,
        selected,
        command_prefix,
        quoted,
        token_start: span.start,
        token_end: span.end,
    });
    set_completion_open(completion_open, true);
}

fn close_completion(
    completion: RwSignal<CompletionState>,
    completion_open: RwSignal<bool>,
    input_view_id: RwSignal<Option<ViewId>>,
) {
    let was_open = completion.get_untracked().open;
    completion.set(CompletionState::default());
    set_completion_open(completion_open, false);
    if was_open {
        if let Some(id) = input_view_id.get_untracked() {
            id.request_layout();
            id.request_focus();
        }
    }
}

/// Returns true if a completion was applied to the input.
fn try_accept_completion(
    input: RwSignal<String>,
    active_cwd: RwSignal<PathBuf>,
    completion: RwSignal<CompletionState>,
    completion_open: RwSignal<bool>,
    input_view_id: RwSignal<Option<ViewId>>,
) -> bool {
    let state = completion.get_untracked();
    if !state.open {
        return false;
    }
    let text = input.get_untracked();
    let cwd = active_cwd.get_untracked();
    let Some((span, items)) = candidates_for_input(&cwd, &text) else {
        close_completion(completion, completion_open, input_view_id);
        return false;
    };
    if !text.starts_with(&state.command_prefix) {
        close_completion(completion, completion_open, input_view_id);
        return false;
    }
    if span.start != state.token_start || span.end != state.token_end {
        close_completion(completion, completion_open, input_view_id);
        return false;
    }
    if items.is_empty() {
        close_completion(completion, completion_open, input_view_id);
        return false;
    }
    let Some(selected) = state.selected else {
        return false;
    };
    let selected = selected.min(items.len() - 1);
    let item = items[selected].clone();
    let result = apply_completion_with_prefix(&state.command_prefix, &span.token, &item, state.quoted);
    refresh_input_display(input, input_view_id, result);
    close_completion(completion, completion_open, input_view_id);
    true
}

fn cycle_selection(completion: RwSignal<CompletionState>, delta: isize) {
    completion.update(|state| {
        if !state.open || state.items.is_empty() {
            return;
        }
        let len = state.items.len() as isize;
        state.selected = Some(match state.selected {
            None => {
                if delta >= 0 {
                    0
                } else {
                    (len - 1) as usize
                }
            }
            Some(cur) => (cur as isize + delta).rem_euclid(len) as usize,
        });
    });
}

fn try_open_completion(
    input: RwSignal<String>,
    active_cwd: RwSignal<PathBuf>,
    completion: RwSignal<CompletionState>,
    completion_open: RwSignal<bool>,
) -> bool {
    let text = input.get_untracked();
    let cwd = active_cwd.get_untracked();
    let Some((span, items)) = candidates_for_input(&cwd, &text) else {
        return false;
    };
    open_completion(input, completion, completion_open, span, items, false);
    true
}

fn dismiss_completion(
    completion: RwSignal<CompletionState>,
    completion_open: RwSignal<bool>,
    input_view_id: RwSignal<Option<ViewId>>,
) {
    close_completion(completion, completion_open, input_view_id);
}

fn remove_completion_overlay(overlay_id: RwSignal<Option<ViewId>>) {
    if let Some(id) = overlay_id.get_untracked() {
        remove_overlay(id);
        overlay_id.set(None);
    }
}

fn completion_popup_panel(
    completion: RwSignal<CompletionState>,
    tokens: RwSignal<ThemeTokens>,
    input: RwSignal<String>,
    active_cwd: RwSignal<PathBuf>,
    input_view_id: RwSignal<Option<ViewId>>,
    completion_open: RwSignal<bool>,
    width: f64,
    panel_height: f64,
) -> impl IntoView {
    let completion_dismiss = completion;
    let completion_open_dismiss = completion_open;
    let input_view_dismiss = input_view_id;

    scroll(
        dyn_container(
            move || completion.get(),
            move |state| {
                let accent = tokens.get_untracked().accent.clone();
                let bg = tokens.get_untracked().input_background.clone();
                let fg = tokens.get_untracked().foreground.clone();
                let border = tokens.get_untracked().block_border.clone();
                let panel_bg = bg.clone();
                let completion_click = completion;
                let completion_open_click = completion_open;
                let input_click = input;
                let cwd_click = active_cwd;
                let input_view_click = input_view_id;

                v_stack_from_iter(state.items.into_iter().enumerate().map(move |(idx, item)| {
                    let label_text = if item.is_dir {
                        format!("{}/", item.label)
                    } else {
                        item.label.clone()
                    };
                    let completion_row = completion_click;
                    let completion_open_row = completion_open_click;
                    let input_row = input_click;
                    let cwd_row = cwd_click;
                    let item_row = item.clone();
                    let is_selected = state.selected == Some(idx);
                    let accent_row = accent.clone();
                    let bg_row = bg.clone();
                    let fg_row = fg.clone();
                    button(label(move || label_text.clone()))
                        .action(move || {
                            let state = completion_row.get_untracked();
                            let text = input_row.get_untracked();
                            let cwd = cwd_row.get_untracked();
                            if !text.starts_with(&state.command_prefix) {
                                return;
                            }
                            if let Some((span, _)) = candidates_for_input(&cwd, &text) {
                                if span.start == state.token_start && span.end == state.token_end {
                                    let result = apply_completion_with_prefix(
                                        &state.command_prefix,
                                        &span.token,
                                        &item_row,
                                        state.quoted,
                                    );
                                    refresh_input_display(input_row, input_view_click, result);
                                }
                            }
                            close_completion(completion_row, completion_open_row, input_view_click);
                        })
                        .style(move |s| {
                            let base = s
                                .width_full()
                                .padding_horiz(8.0)
                                .padding_vert(2.0)
                                .font_family("monospace".to_string())
                                .font_size(12.0);
                            if is_selected {
                                base.background(parse_color(&accent_row).multiply_alpha(0.35))
                                    .color(parse_color(&fg_row))
                            } else {
                                base.background(parse_color(&bg_row))
                                    .color(parse_color(&fg_row))
                            }
                        })
                }))
                .style(move |s| {
                    s.flex_col()
                        .width(width)
                        .border(1.0)
                        .border_color(parse_color(&border))
                        .border_radius(4.0)
                        .background(parse_color(&panel_bg))
                })
                .into_any()
            },
        ),
    )
    .scroll_to(move || {
        let state = completion.get();
        let selected = state.selected?;
        Some(Point::new(0.0, popup_scroll_y(selected, state.items.len())))
    })
    .on_event_stop(EventListener::KeyDown, move |event| {
        if let Event::KeyDown(key_event) = event {
            if key_event.key.logical_key == Key::Named(NamedKey::Escape) {
                dismiss_completion(
                    completion_dismiss,
                    completion_open_dismiss,
                    input_view_dismiss,
                );
            }
        }
    })
    .style(move |s| s.width(width).height(panel_height))
}

fn show_completion_overlay(
    completion: RwSignal<CompletionState>,
    tokens: RwSignal<ThemeTokens>,
    input: RwSignal<String>,
    active_cwd: RwSignal<PathBuf>,
    input_view_id: RwSignal<Option<ViewId>>,
    completion_open: RwSignal<bool>,
    overlay_id: RwSignal<Option<ViewId>>,
) {
    if overlay_id.get_untracked().is_some() {
        return;
    }
    let Some(anchor_id) = input_view_id.get_untracked() else {
        return;
    };
    let rect = anchor_id.layout_rect();
    let item_count = completion.get_untracked().items.len();
    let popup_height = popup_content_height(item_count);
    let width = rect.width().max(200.0);
    let x = rect.x0;
    let y = (rect.y0 - popup_height - 4.0).max(0.0);
    let panel_height = popup_height;
    let id = add_overlay(Point::new(x, y), move |_| {
        completion_popup_panel(
            completion,
            tokens,
            input,
            active_cwd,
            input_view_id,
            completion_open,
            width,
            panel_height,
        )
        .into_any()
    });
    overlay_id.set(Some(id));
}

pub fn command_input_view(
    input: RwSignal<String>,
    active_cwd: RwSignal<PathBuf>,
    tokens: RwSignal<ThemeTokens>,
    completion_open: RwSignal<bool>,
    dismiss_request: RwSignal<u32>,
    on_submit: impl Fn() + 'static + Clone,
) -> impl IntoView {
    let completion = RwSignal::new(CompletionState::default());
    let input_view_id = RwSignal::new(None::<ViewId>);
    let overlay_id = RwSignal::new(None::<ViewId>);

    let completion_overlay = completion;
    let tokens_overlay = tokens;
    let input_overlay = input;
    let cwd_overlay = active_cwd;
    let input_view_overlay = input_view_id;
    let completion_open_overlay = completion_open;
    let overlay_id_effect = overlay_id;
    create_effect(move |_| {
        let open = completion_overlay.get().open;
        if !open {
            remove_completion_overlay(overlay_id_effect);
            return;
        }
        let _ = completion_overlay.get().selected;
        if overlay_id_effect.get_untracked().is_some() {
            return;
        }
        let completion_deferred = completion_overlay;
        let tokens_deferred = tokens_overlay;
        let input_deferred = input_overlay;
        let cwd_deferred = cwd_overlay;
        let input_view_deferred = input_view_overlay;
        let completion_open_deferred = completion_open_overlay;
        let overlay_id_deferred = overlay_id_effect;
        exec_after(Duration::from_millis(0), move |_| {
            if !completion_deferred.get_untracked().open {
                return;
            }
            show_completion_overlay(
                completion_deferred,
                tokens_deferred,
                input_deferred,
                cwd_deferred,
                input_view_deferred,
                completion_open_deferred,
                overlay_id_deferred,
            );
        });
    });

    let completion_ext = completion;
    let completion_open_ext = completion_open;
    let input_view_ext = input_view_id;
    create_effect(move |_| {
        let _ = dismiss_request.get();
        if completion_ext.get_untracked().open {
            dismiss_completion(completion_ext, completion_open_ext, input_view_ext);
        }
    });

    let completion_sync = completion;
    let completion_open_sync = completion_open;
    let input_sync = input;
    let cwd_sync = active_cwd;
    let input_view_sync = input_view_id;
    create_effect(move |_| {
        let text = input_sync.get();
        if !completion_sync.get_untracked().open {
            return;
        }
        let cwd = cwd_sync.get_untracked();
        if let Some((span, items)) = candidates_for_input(&cwd, &text) {
            open_completion(
                input_sync,
                completion_sync,
                completion_open_sync,
                span,
                items,
                true,
            );
        } else {
            close_completion(completion_sync, completion_open_sync, input_view_sync);
        }
    });

    let completion_tab = completion;
    let completion_open_tab = completion_open;
    let input_tab = input;
    let cwd_tab = active_cwd;

    let completion_enter = completion;
    let completion_open_enter = completion_open;
    let input_enter = input;
    let cwd_enter = active_cwd;
    let input_view_enter = input_view_id;
    let on_submit_enter = on_submit.clone();

    let completion_focus = completion;
    let completion_open_focus = completion_open;
    let input_view_focus = input_view_id;

    let completion_arrows = completion;

    let input_field = text_input(input)
        .keyboard_navigable()
        .on_event_cont(EventListener::FocusLost, move |_| {
            if !completion_focus.get_untracked().open {
                return;
            }
            let completion_delay = completion_focus;
            let completion_open_delay = completion_open_focus;
            let input_view_delay = input_view_focus;
            exec_after(Duration::from_millis(20), move |_| {
                if completion_delay.get_untracked().open {
                    dismiss_completion(
                        completion_delay,
                        completion_open_delay,
                        input_view_delay,
                    );
                }
            });
        })
        .on_key_down(Key::Named(NamedKey::ArrowUp), |_| true, move |_| {
            if completion_arrows.get_untracked().open {
                cycle_selection(completion_arrows, -1);
            }
        })
        .on_key_down(Key::Named(NamedKey::ArrowDown), |_| true, move |_| {
            if completion_arrows.get_untracked().open {
                cycle_selection(completion_arrows, 1);
            }
        })
        .on_key_down(Key::Named(NamedKey::Tab), |_| true, move |_| {
            let state = completion_tab.get_untracked();
            if state.open {
                cycle_selection(completion_tab, 1);
            } else {
                let _ = try_open_completion(input_tab, cwd_tab, completion_tab, completion_open_tab);
            }
        })
        .on_key_down(Key::Named(NamedKey::Enter), |_| true, move |_| {
            if completion_enter.get_untracked().open {
                if !try_accept_completion(
                    input_enter,
                    cwd_enter,
                    completion_enter,
                    completion_open_enter,
                    input_view_enter,
                ) {
                    on_submit_enter();
                }
            } else {
                on_submit_enter();
            }
        })
        .style(move |_s| {
            input_style(&tokens.get_untracked())
                .flex_grow(1.0)
                .flex_shrink(1.0)
                .width_full()
                .font_family("monospace".to_string())
        });
    input_view_id.set(Some(input_field.id()));

    let input_row = h_stack((
        label(|| "$ ".to_string()).style(move |s| {
            s.font_family("monospace".to_string())
                .color(parse_color(&tokens.get_untracked().accent))
                .flex_shrink(0.0)
        }),
        input_field,
    ))
    .style(|s| s.width_full().flex_shrink(0.0).min_width(0.0));

    input_row
        .on_cleanup(move || {
            remove_completion_overlay(overlay_id);
        })
        .style(|s| s.width_full().flex_shrink(0.0).padding_vert(8.0))
}
