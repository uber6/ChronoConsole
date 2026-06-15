use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use chrono_config::AppConfig;
use chrono_core::{
    Block, BlockId, PaneId, Session, SessionId, SplitDirection, TabId,
};
use chrono_pty::{PtyConfig, PtyEvent, PtySession};
use chrono_shell_integration::{BlockEvent, BlockFsm, Osc133Parser, shell_launch_config};
use chrono_storage::BlockStore;
use chrono_vt::TermGrid;
use parking_lot::Mutex;

use crate::tab_manager::TabManager;

#[derive(Debug, Clone)]
pub enum SessionEvent {
    BlockCompleted { pane_id: PaneId, block: Block },
    OutputUpdated { pane_id: PaneId },
    BlocksChanged { pane_id: PaneId },
    PaneTitleChanged { pane_id: PaneId, title: String },
}

pub struct PaneSession {
    pub pane_id: PaneId,
    pub session: Session,
    pty: PtySession,
    grid: TermGrid,
    fsm: BlockFsm,
    osc_parser: Osc133Parser,
    blocks: Vec<Block>,
    cols: u16,
    rows: u16,
    last_output_cap: usize,
}

impl PaneSession {
    pub fn new(
        pane_id: PaneId,
        config: &AppConfig,
        cols: u16,
        rows: u16,
    ) -> chrono_core::Result<Self> {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
        let session = Session::new(&config.shell.program, &cwd);

        let launch = shell_launch_config(&config.shell.program);
        let mut args = launch.args;
        args.extend(config.shell.args.clone());

        let pty = PtySession::spawn(PtyConfig {
            shell: config.shell.program.clone(),
            args,
            env: launch.env,
            cwd: cwd.clone(),
            cols,
            rows,
        })?;

        let grid = TermGrid::new(cols as usize, rows as usize);
        let fsm = BlockFsm::new(&config.shell.program, cwd.to_string_lossy());

        Ok(Self {
            pane_id,
            session,
            pty,
            grid,
            fsm,
            osc_parser: Osc133Parser::new(),
            blocks: Vec::new(),
            cols,
            rows,
            last_output_cap: config.performance.block_output_cap_kb * 1024,
        })
    }

    pub fn poll(&mut self) -> Vec<SessionEvent> {
        let mut events = Vec::new();
        while let Ok(pty_event) = self.pty.event_receiver().try_recv() {
            match pty_event {
                PtyEvent::Output(bytes) => {
                    self.grid.process_bytes(&bytes);
                    let osc_events = self.osc_parser.feed(&bytes);
                    for event in osc_events {
                        match event {
                            BlockEvent::CwdChanged(cwd) => {
                                self.session.cwd = PathBuf::from(&cwd);
                                self.fsm.handle_event(BlockEvent::CwdChanged(cwd));
                            }
                            BlockEvent::RawOutput(ref data) => {
                                let _ = self.fsm.handle_event(event.clone());
                                if self.grid.is_alternate_screen() {
                                    // TUI apps: skip block splitting
                                }
                                let _ = data;
                            }
                            BlockEvent::CommandEnd { exit_code } => {
                                if let Some(block) = self
                                    .fsm
                                    .handle_event(BlockEvent::CommandEnd { exit_code })
                                {
                                    let mut completed = block;
                                    if completed.output.data.len() > self.last_output_cap {
                                        completed.output.data.truncate(self.last_output_cap);
                                    }
                                    self.blocks.push(completed.clone());
                                    self.session.blocks.push(completed.id);
                                    events.push(SessionEvent::BlockCompleted {
                                        pane_id: self.pane_id,
                                        block: completed,
                                    });
                                }
                            }
                            other => {
                                let _ = self.fsm.handle_event(other);
                            }
                        }
                    }
                    events.push(SessionEvent::OutputUpdated {
                        pane_id: self.pane_id,
                    });
                }
                PtyEvent::Exit(code) => {
                    events.push(SessionEvent::PaneTitleChanged {
                        pane_id: self.pane_id,
                        title: format!("exited ({code})"),
                    });
                }
            }
        }
        events
    }

    pub fn write_input(&mut self, data: &[u8]) -> chrono_core::Result<()> {
        self.pty.write(data)
    }

    pub fn resize(&mut self, cols: u16, rows: u16) -> chrono_core::Result<()> {
        self.cols = cols;
        self.rows = rows;
        self.grid.resize(cols as usize, rows as usize);
        self.pty.resize(cols, rows)
    }

    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    pub fn visible_lines(&self, max_rows: usize) -> Vec<String> {
        self.grid.visible_lines(max_rows.min(self.rows as usize))
    }

    pub fn session_id(&self) -> SessionId {
        self.session.id
    }

    pub fn grid_cols(&self) -> usize {
        self.grid.cols()
    }

    pub fn cwd(&self) -> &PathBuf {
        &self.session.cwd
    }
}

pub struct SessionManager {
    pub tab_manager: TabManager,
    panes: HashMap<PaneId, PaneSession>,
    store: Arc<Mutex<BlockStore>>,
    config: AppConfig,
    active_tab: TabId,
}

impl SessionManager {
    pub fn new(config: AppConfig, store: BlockStore) -> chrono_core::Result<Self> {
        let store = Arc::new(Mutex::new(store));
        let tab_manager = TabManager::new("Shell".into());
        let pane_id = tab_manager.active_pane();
        let tab_id = tab_manager.active_tab_id();

        let pane_session = PaneSession::new(pane_id, &config, 80, 24)?;
        let session_id = pane_session.session_id();
        store
            .lock()
            .upsert_session(session_id, &config.shell.program, "/")?;

        let mut panes = HashMap::new();
        panes.insert(pane_id, pane_session);

        Ok(Self {
            active_tab: tab_id,
            tab_manager,
            panes,
            store,
            config,
        })
    }

    pub fn poll_all(&mut self) -> Vec<SessionEvent> {
        let mut all = Vec::new();
        let pane_ids: Vec<PaneId> = self.panes.keys().copied().collect();
        for pane_id in pane_ids {
            let events = self.panes.get_mut(&pane_id).map(|p| p.poll()).unwrap_or_default();
            for event in &events {
                if let SessionEvent::BlockCompleted { block, .. } = event {
                    if let Some(ps) = self.panes.get(&pane_id) {
                        let tab_id = self
                            .tab_manager
                            .tab_id_for_pane(pane_id)
                            .unwrap_or(self.active_tab);
                        if let Err(e) = self.store.lock().save_block(
                            ps.session_id(),
                            Some(tab_id),
                            block,
                        ) {
                            tracing::warn!("failed to save block {}: {e}", block.id);
                        }
                    }
                }
            }
            all.extend(events);
        }
        all
    }

    pub fn active_pane_session(&mut self) -> Option<&mut PaneSession> {
        let pane_id = self.tab_manager.active_pane();
        self.panes.get_mut(&pane_id)
    }

    pub fn active_pane_cwd(&self) -> Option<PathBuf> {
        let pane_id = self.tab_manager.active_pane();
        self.panes.get(&pane_id).map(|p| p.cwd().clone())
    }

    pub fn pane_session(&self, pane_id: PaneId) -> Option<&PaneSession> {
        self.panes.get(&pane_id)
    }

    pub fn pane_session_mut(&mut self, pane_id: PaneId) -> Option<&mut PaneSession> {
        self.panes.get_mut(&pane_id)
    }

    pub fn new_tab(&mut self) -> chrono_core::Result<TabId> {
        let tab_id = self.tab_manager.new_tab(format!("Tab {}", self.tab_manager.tab_count() + 1));
        let pane_id = self.tab_manager.active_pane();
        let pane = PaneSession::new(pane_id, &self.config, 80, 24)?;
        self.store
            .lock()
            .upsert_session(pane.session_id(), &self.config.shell.program, "/")?;
        self.panes.insert(pane_id, pane);
        self.active_tab = tab_id;
        Ok(tab_id)
    }

    pub fn split_active_pane(&mut self, direction: SplitDirection) -> chrono_core::Result<PaneId> {
        let current = self.tab_manager.active_pane();
        let new_pane_id = PaneId::new();
        let pane = PaneSession::new(new_pane_id, &self.config, 80, 24)?;
        self.store
            .lock()
            .upsert_session(pane.session_id(), &self.config.shell.program, "/")?;
        self.panes.insert(new_pane_id, pane);
        self.tab_manager.split_pane(current, new_pane_id, direction);
        Ok(new_pane_id)
    }

    pub fn focus_next_pane(&mut self) {
        self.tab_manager.focus_next_pane();
    }

    pub fn set_active_tab(&mut self, tab_id: TabId) {
        if self.tab_manager.set_active_tab(tab_id) {
            self.active_tab = tab_id;
        }
    }

    pub fn search_blocks(&self, query: &str) -> chrono_core::Result<Vec<BlockId>> {
        self.store.lock().search_blocks(query, 50)
    }

    pub fn get_block(&self, block_id: BlockId) -> chrono_core::Result<Option<Block>> {
        self.store.lock().get_block(block_id)
    }

    pub fn tab_manager(&self) -> &TabManager {
        &self.tab_manager
    }

    pub fn tab_manager_mut(&mut self) -> &mut TabManager {
        &mut self.tab_manager
    }

    pub fn config(&self) -> &AppConfig {
        &self.config
    }

    pub fn all_pane_ids(&self) -> Vec<PaneId> {
        self.panes.keys().copied().collect()
    }
}
