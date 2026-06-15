use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use chrono_config::{AppConfig, ThemeTokens};
use chrono_core::SplitDirection;
use chrono_session::SessionManager;
use chrono_storage::BlockStore;
use floem::action::exec_after;
use floem::event::{Event, EventListener};
use floem::keyboard::Key;
use floem::prelude::*;
use floem::views::Decorators;
use parking_lot::Mutex;

use crate::block_view::{block_list_view, search_bar, terminal_output_view, BlockItem};
use crate::command_input::command_input_view;
use crate::keybindings::matches_binding;
use crate::theme::parse_color;

pub fn launch(config: AppConfig) {
    let store = BlockStore::open(BlockStore::default_path()).expect("open block store");
    let manager = Arc::new(Mutex::new(
        SessionManager::new(config.clone(), store).expect("create session manager"),
    ));
    let theme = chrono_config::ConfigManager::load()
        .map(|c| c.theme())
        .unwrap_or_else(|_| chrono_config::theme_tokens("chrono-dark"));

    let blocks = RwSignal::new(Vec::<BlockItem>::new());
    let lines = RwSignal::new(Vec::<String>::new());
    let input = RwSignal::new(String::new());
    let search_query = RwSignal::new(String::new());
    let active_tab_title = RwSignal::new(String::from("Shell"));
    let tab_revision = RwSignal::new(0u32);
    let scroll_to_bottom = RwSignal::new(0u32);
    let classic_mode = RwSignal::new(config.classic_mode);
    let tokens = RwSignal::new(theme);
    let active_cwd = RwSignal::new(
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")),
    );
    let completion_open = RwSignal::new(false);
    let dismiss_completion_request = RwSignal::new(0u32);

    start_poll_loop(
        manager.clone(),
        blocks,
        lines,
        active_tab_title,
        scroll_to_bottom,
        active_cwd,
    );

    let scroll_on_send = scroll_to_bottom;

    let tab_revision_kb = tab_revision;
    let tab_revision_tabs = tab_revision;

    let manager_input = manager.clone();
    let send_input = move || {
        let text = input.get_untracked();
        if text.is_empty() {
            return;
        }
        let mut bytes = text.into_bytes();
        bytes.push(b'\n');
        if let Some(pane) = manager_input.lock().active_pane_session() {
            let _ = pane.write_input(&bytes);
        }
        input.set(String::new());
        scroll_on_send.update(|n| *n += 1);
    };

    let manager_kb = manager.clone();
    let keybindings = config.keybindings.clone();

    let manager_tabs = manager.clone();
    let tab_tokens = tokens.get_untracked();
    let block_theme = tokens.get_untracked();
    let output_theme = tokens.get_untracked();

    floem::launch(move || {
        container(
            v_stack((
                tab_bar(manager_tabs, active_tab_title, tab_revision_tabs, tab_tokens),
                search_bar(search_query, tokens.get_untracked(), {
                    let manager = manager.clone();
                    move || {
                        let q = search_query.get_untracked();
                        if q.is_empty() {
                            return;
                        }
                        if let Ok(ids) = manager.lock().search_blocks(&q) {
                            tracing::info!("search results: {:?}", ids);
                        }
                    }
                }),
                dyn_container(
                    move || classic_mode.get(),
                    move |classic| {
                        if classic {
                            terminal_output_view(lines, output_theme.clone()).into_any()
                        } else {
                            block_list_view(
                                blocks,
                                block_theme.clone(),
                                input,
                                scroll_to_bottom,
                            )
                            .into_any()
                        }
                    },
                )
                .style(|s| {
                    s.width_full()
                        .height_full()
                        .flex_grow(1.0)
                        .flex_basis(0.0)
                        .min_height(0.0)
                }),
                command_input_view(
                    input,
                    active_cwd,
                    tokens,
                    completion_open,
                    dismiss_completion_request,
                    send_input,
                ),
            ))
            .style(|s| s.width_full().height_full().flex_col()),
        )
        .style(move |s| {
            let t = tokens.get();
            s.size(100.pct(), 100.pct())
                .flex_col()
                .background(parse_color(&t.background))
                .color(parse_color(&t.foreground))
        })
        .keyboard_navigable()
        .on_event_cont(EventListener::KeyDown, move |event| {
            if let Event::KeyDown(key_event) = event {
                if completion_open.get_untracked() {
                    let ctrl_bracket = key_event.modifiers.control()
                        && matches!(
                            &key_event.key.logical_key,
                            Key::Character(ch) if ch.as_str() == "]"
                        );
                    if ctrl_bracket {
                        dismiss_completion_request.update(|n| *n += 1);
                        return;
                    }
                }

                let key = key_name(&key_event.key.logical_key);
                let ctrl = key_event.modifiers.control();
                let shift = key_event.modifiers.shift();

                if matches_binding(&keybindings.new_tab, &key, ctrl, shift) {
                    let result = manager_kb.lock().new_tab();
                    if result.is_ok() {
                        active_tab_title.set(
                            manager_kb
                                .lock()
                                .tab_manager()
                                .active_tab()
                                .title
                                .clone(),
                        );
                        tab_revision_kb.update(|n| *n += 1);
                    }
                } else if matches_binding(&keybindings.split_vertical, &key, ctrl, shift) {
                    let _ = manager_kb.lock().split_active_pane(SplitDirection::Vertical);
                } else if matches_binding(&keybindings.split_horizontal, &key, ctrl, shift) {
                    let _ = manager_kb.lock().split_active_pane(SplitDirection::Horizontal);
                } else if matches_binding(&keybindings.focus_next_pane, &key, ctrl, shift) {
                    manager_kb.lock().focus_next_pane();
                }
            }
        })
    });
}

fn start_poll_loop(
    manager: Arc<Mutex<SessionManager>>,
    blocks: RwSignal<Vec<BlockItem>>,
    lines: RwSignal<Vec<String>>,
    active_tab_title: RwSignal<String>,
    scroll_to_bottom: RwSignal<u32>,
    active_cwd: RwSignal<PathBuf>,
) {
    fn schedule(
        manager: Arc<Mutex<SessionManager>>,
        blocks: RwSignal<Vec<BlockItem>>,
        lines: RwSignal<Vec<String>>,
        active_tab_title: RwSignal<String>,
        scroll_to_bottom: RwSignal<u32>,
        active_cwd: RwSignal<PathBuf>,
    ) {
        exec_after(Duration::from_millis(16), move |_| {
            let prev_block_count = blocks.get_untracked().len();
            let (line_items, block_items, tab_title, cwd) = {
                let mut mgr = manager.lock();
                mgr.poll_all();
                let max_rows = mgr.config().performance.live_grid_row_cap;
                let mut out = (
                    Vec::new(),
                    Vec::new(),
                    String::new(),
                    PathBuf::from("/"),
                );
                let tab_title = mgr.tab_manager().active_tab().title.clone();
                if let Some(pane) = mgr.active_pane_session() {
                    let visible = pane.visible_lines(max_rows);
                    let block_items: Vec<BlockItem> = pane
                        .blocks()
                        .iter()
                        .map(|b| BlockItem {
                            block: b.clone(),
                        })
                        .collect();
                    out = (
                        visible,
                        block_items,
                        tab_title,
                        pane.cwd().clone(),
                    );
                } else if let Some(cwd) = mgr.active_pane_cwd() {
                    out.3 = cwd;
                }
                out
            };
            let new_block_count = block_items.len();
            lines.set(line_items);
            blocks.set(block_items);
            active_cwd.set(cwd);
            if new_block_count != prev_block_count {
                scroll_to_bottom.update(|n| *n += 1);
            }
            active_tab_title.set(tab_title);
            schedule(
                manager,
                blocks,
                lines,
                active_tab_title,
                scroll_to_bottom,
                active_cwd,
            );
        });
    }
    schedule(
        manager,
        blocks,
        lines,
        active_tab_title,
        scroll_to_bottom,
        active_cwd,
    );
}

fn key_name(key: &Key) -> String {
    match key {
        Key::Character(s) => s.to_string(),
        Key::Named(n) => format!("{n:?}"),
        _ => String::new(),
    }
}

fn tab_bar(
    manager: Arc<Mutex<SessionManager>>,
    active_title: RwSignal<String>,
    tab_revision: RwSignal<u32>,
    tokens: ThemeTokens,
) -> impl IntoView {
    let accent = tokens.accent.clone();
    let block_header = tokens.block_header.clone();
    let bar_bg = tokens.block_header.clone();
    let manager_list = Arc::clone(&manager);
    let manager_new_tab = Arc::clone(&manager);

    h_stack((
        dyn_stack(
            move || {
                let _ = tab_revision.get();
                manager_list
                    .lock()
                    .tab_manager()
                    .tabs()
                    .map(|t| (t.id, t.title.clone()))
                    .collect::<Vec<_>>()
            },
            |(id, _)| format!("{id}"),
            move |(tab_id, title)| {
                let manager_click = Arc::clone(&manager);
                let manager_active = Arc::clone(&manager);
                let accent = accent.clone();
                let block_header = block_header.clone();
                let tab_title_label = title.clone();
                let tab_title_action = title.clone();
                let is_active = move || {
                    let _ = tab_revision.get();
                    manager_active.lock().tab_manager().active_tab_id() == tab_id
                };
                button(label(move || tab_title_label.clone()))
                    .action(move || {
                        manager_click.lock().set_active_tab(tab_id);
                        active_title.set(tab_title_action.clone());
                        tab_revision.update(|n| *n += 1);
                    })
                    .style(move |s| {
                        let base = s.padding_horiz(12.0).padding_vert(6.0).margin_right(4.0);
                        if is_active() {
                            base.background(parse_color(&accent))
                                .color(Color::rgb8(255, 255, 255))
                        } else {
                            base.background(parse_color(&block_header))
                        }
                    })
            },
        )
        .style(|s| s.flex_row()),
        button("+ Tab")
            .action(move || {
                let result = manager_new_tab.lock().new_tab();
                if result.is_ok() {
                    active_title.set(
                        manager_new_tab
                            .lock()
                            .tab_manager()
                            .active_tab()
                            .title
                            .clone(),
                    );
                    tab_revision.update(|n| *n += 1);
                }
            })
            .style(|s| s.padding_horiz(8.0).margin_left(8.0)),
    ))
    .style(move |s| {
        s.width_full()
            .padding(8.0)
            .background(parse_color(&bar_bg))
            .flex_shrink(0.0)
    })
}
