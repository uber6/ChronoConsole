use chrono::Utc;
use chrono_core::{Block, BlockId, BlockStatus};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockEvent {
    PromptStart,
    InputReady,
    CommandStart { command: String },
    CommandEnd { exit_code: i32 },
    CwdChanged(String),
    RawOutput(Vec<u8>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FsmState {
    Idle,
    PromptOpen,
    InputReady,
    Running,
}

pub struct BlockFsm {
    state: FsmState,
    current_block: Option<Block>,
    pending_command: String,
    output_buffer: Vec<u8>,
    shell: String,
    cwd: String,
}

impl BlockFsm {
    pub fn new(shell: impl Into<String>, cwd: impl Into<String>) -> Self {
        Self {
            state: FsmState::Idle,
            current_block: None,
            pending_command: String::new(),
            output_buffer: Vec::new(),
            shell: shell.into(),
            cwd: cwd.into(),
        }
    }

    pub fn handle_event(&mut self, event: BlockEvent) -> Option<Block> {
        match (&self.state, event) {
            (_, BlockEvent::RawOutput(bytes)) => {
                self.output_buffer.extend_from_slice(&bytes);
                None
            }
            (_, BlockEvent::PromptStart) => {
                self.state = FsmState::PromptOpen;
                self.start_block();
                None
            }
            (_, BlockEvent::InputReady) => {
                self.state = FsmState::InputReady;
                if let Some(block) = &mut self.current_block {
                    block.status = BlockStatus::InputReady;
                }
                None
            }
            (_, BlockEvent::CommandStart { command }) => {
                self.state = FsmState::Running;
                self.output_buffer.clear();
                self.pending_command = command;
                if let Some(block) = &mut self.current_block {
                    block.command = self.pending_command.clone();
                    block.status = BlockStatus::Running;
                    block.started_at = Utc::now();
                }
                None
            }
            (_, BlockEvent::CommandEnd { exit_code }) => {
                self.state = FsmState::Idle;
                if let Some(mut block) = self.current_block.take() {
                    block.exit_code = Some(exit_code);
                    block.finished_at = Some(Utc::now());
                    block.status = BlockStatus::Finished;
                    block.output = chrono_core::BlockOutput::ansi(self.output_buffer.clone());
                    self.output_buffer.clear();
                    return Some(block);
                }
                None
            }
            (_, BlockEvent::CwdChanged(cwd)) => {
                self.cwd = cwd;
                None
            }
        }
    }

    pub fn current_block_id(&self) -> Option<BlockId> {
        self.current_block.as_ref().map(|b| b.id)
    }

    pub fn active_block(&self) -> Option<&Block> {
        self.current_block.as_ref()
    }

    pub fn set_cwd(&mut self, cwd: impl Into<String>) {
        self.cwd = cwd.into();
    }

    pub fn cwd(&self) -> &str {
        &self.cwd
    }

    fn start_block(&mut self) {
        let mut block = Block::new(self.shell.clone(), self.cwd.clone());
        block.status = BlockStatus::Prompt;
        self.current_block = Some(block);
        self.output_buffer.clear();
        self.pending_command.clear();
    }
}

#[derive(Default)]
pub struct Osc133Parser {
    in_esc: bool,
    in_osc: bool,
    osc_payload: Vec<u8>,
}

impl Osc133Parser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, data: &[u8]) -> Vec<BlockEvent> {
        let mut events = Vec::new();
        for &byte in data {
            if self.in_esc {
                if byte == b']' {
                    self.in_esc = false;
                    self.in_osc = true;
                    self.osc_payload.clear();
                } else if byte != b'\x1b' {
                    self.in_esc = false;
                    events.push(BlockEvent::RawOutput(vec![0x1b, byte]));
                }
                continue;
            }

            if self.in_osc {
                if byte == 0x07 || byte == b'\x1b' {
                    self.in_osc = false;
                    if let Some(event) = self.parse_osc(&self.osc_payload) {
                        events.push(event);
                    }
                    self.osc_payload.clear();
                    if byte == b'\x1b' {
                        self.in_esc = true;
                    }
                } else {
                    self.osc_payload.push(byte);
                }
                continue;
            }

            if byte == b'\x1b' {
                self.in_esc = true;
            } else {
                events.push(BlockEvent::RawOutput(vec![byte]));
            }
        }
        events
    }

    fn parse_osc(&self, payload: &[u8]) -> Option<BlockEvent> {
        let text = std::str::from_utf8(payload).ok()?;
        if text.starts_with("133") {
            return self.parse_osc133(text);
        }
        if text.starts_with('7') {
            return parse_osc7(text).map(BlockEvent::CwdChanged);
        }
        None
    }

    fn parse_osc133(&self, text: &str) -> Option<BlockEvent> {
        let parts: Vec<&str> = text.split(';').collect();
        match parts.first().copied() {
            Some("133") if parts.len() == 2 && parts[1] == "A" => Some(BlockEvent::PromptStart),
            Some("133") if parts.len() == 2 && parts[1] == "B" => Some(BlockEvent::InputReady),
            Some("133") if parts.len() >= 2 && parts[1] == "C" => {
                let command = parts.get(2).unwrap_or(&"").to_string();
                Some(BlockEvent::CommandStart { command })
            }
            Some("133") if parts.len() >= 2 && parts[1] == "D" => {
                let exit_code = parts.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
                Some(BlockEvent::CommandEnd { exit_code })
            }
            _ => None,
        }
    }
}

/// Parse OSC 7 (`file://host/path`) into a filesystem path string.
pub fn parse_osc7(payload: &str) -> Option<String> {
    let url = payload.strip_prefix('7')?.strip_prefix(';')?.strip_prefix("file://")?;
    let path = if url.starts_with('/') {
        url.to_string()
    } else {
        let slash = url.find('/')?;
        url[slash..].to_string()
    };
    if path.is_empty() {
        None
    } else {
        Some(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn osc_sequence(payload: &str) -> Vec<u8> {
        let mut seq = vec![0x1b, b']'];
        seq.extend_from_slice(payload.as_bytes());
        seq.push(0x07);
        seq
    }

    fn apply_events(fsm: &mut BlockFsm, events: Vec<BlockEvent>) {
        for event in events {
            let _ = fsm.handle_event(event);
        }
    }

    #[test]
    fn parses_full_command_lifecycle() {
        let mut fsm = BlockFsm::new("bash", "/home");
        let mut parser = Osc133Parser::new();

        apply_events(&mut fsm, parser.feed(&osc_sequence("133;A")));
        apply_events(&mut fsm, parser.feed(&osc_sequence("133;B")));
        apply_events(&mut fsm, parser.feed(&osc_sequence("133;C;echo hello")));
        apply_events(&mut fsm, parser.feed(b"hello world\n"));

        let events = parser.feed(&osc_sequence("133;D;0"));
        assert!(events.iter().any(|e| matches!(
            e,
            BlockEvent::CommandEnd { exit_code: 0 }
        )));
        let block = fsm.handle_event(BlockEvent::CommandEnd { exit_code: 0 });
        assert!(block.is_some());
        assert!(fsm.active_block().is_none());
    }

    #[test]
    fn handles_partial_osc_sequences() {
        let mut fsm = BlockFsm::new("zsh", "/tmp");
        let mut parser = Osc133Parser::new();

        let part1 = vec![0x1b, b']', b'1', b'3', b'3'];
        let part2 = vec![b';', b'A', 0x07];
        apply_events(&mut fsm, parser.feed(&part1));
        let events = parser.feed(&part2);
        assert!(events.iter().any(|e| matches!(e, BlockEvent::PromptStart)));
    }

    #[test]
    fn parses_osc7_absolute_path() {
        let mut parser = Osc133Parser::new();
        let events = parser.feed(&osc_sequence("7;file:///tmp/foo"));
        assert_eq!(
            events,
            vec![BlockEvent::CwdChanged("/tmp/foo".into())]
        );
    }

    #[test]
    fn parses_osc7_host_path() {
        let mut parser = Osc133Parser::new();
        let events = parser.feed(&osc_sequence("7;file://myhost/home/user"));
        assert_eq!(
            events,
            vec![BlockEvent::CwdChanged("/home/user".into())]
        );
    }

    #[test]
    fn osc7_updates_fsm_cwd() {
        let mut fsm = BlockFsm::new("bash", "/");
        fsm.handle_event(BlockEvent::CwdChanged("/tmp".into()));
        assert_eq!(fsm.cwd(), "/tmp");
    }

    #[test]
    fn records_exit_code() {
        let mut fsm = BlockFsm::new("bash", "/");
        let mut parser = Osc133Parser::new();

        apply_events(&mut fsm, parser.feed(&osc_sequence("133;A")));
        apply_events(&mut fsm, parser.feed(&osc_sequence("133;B")));
        apply_events(&mut fsm, parser.feed(&osc_sequence("133;C;false")));
        let events = parser.feed(&osc_sequence("133;D;1"));

        assert!(events.iter().any(|e| matches!(
            e,
            BlockEvent::CommandEnd { exit_code: 1 }
        )));
        let block = fsm.handle_event(BlockEvent::CommandEnd { exit_code: 1 });
        assert_eq!(block.and_then(|b| b.exit_code), Some(1));
    }
}
