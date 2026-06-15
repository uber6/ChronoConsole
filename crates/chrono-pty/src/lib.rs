use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, unbounded};
use parking_lot::Mutex;
use portable_pty::{Child, CommandBuilder, MasterPty, NativePtySystem, PtySize, PtySystem};

use chrono_core::{ChronoError, Result};

#[derive(Debug, Clone)]
pub struct PtyConfig {
    pub shell: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: PathBuf,
    pub cols: u16,
    pub rows: u16,
}

impl Default for PtyConfig {
    fn default() -> Self {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into());
        Self {
            shell,
            args: vec![],
            env: vec![],
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")),
            cols: 80,
            rows: 24,
        }
    }
}

#[derive(Debug, Clone)]
pub enum PtyEvent {
    Output(Vec<u8>),
    Exit(i32),
}

pub struct PtySession {
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Arc<Mutex<Box<dyn MasterPty + Send>>>,
    child: Arc<Mutex<Box<dyn Child + Send + Sync>>>,
    reader_handle: JoinHandle<()>,
    event_rx: Receiver<PtyEvent>,
}

impl PtySession {
    pub fn spawn(config: PtyConfig) -> Result<Self> {
        let pty_system = NativePtySystem::default();
        let pair = pty_system
            .openpty(PtySize {
                rows: config.rows,
                cols: config.cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| ChronoError::Pty(e.to_string()))?;

        let mut cmd = CommandBuilder::new(&config.shell);
        for arg in &config.args {
            cmd.arg(arg);
        }
        cmd.cwd(&config.cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("CHRONO_CONSOLE", "1");
        cmd.env("TERM_PROGRAM", "ChronoConsole");
        for (key, value) in &config.env {
            cmd.env(key, value);
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| ChronoError::Pty(e.to_string()))?;

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| ChronoError::Pty(e.to_string()))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| ChronoError::Pty(e.to_string()))?;

        let (event_tx, event_rx) = unbounded();
        let child = Arc::new(Mutex::new(child));
        let child_reader = child.clone();
        let writer = Arc::new(Mutex::new(writer));
        let master = Arc::new(Mutex::new(pair.master));

        let reader_handle = thread::spawn(move || {
            let mut buf = [0u8; 4096];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => {
                        let code = child_reader
                            .lock()
                            .try_wait()
                            .ok()
                            .flatten()
                            .map(|s| s.exit_code() as i32)
                            .unwrap_or(0);
                        let _ = event_tx.send(PtyEvent::Exit(code));
                        break;
                    }
                    Ok(n) => {
                        let _ = event_tx.send(PtyEvent::Output(buf[..n].to_vec()));
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(4));
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            writer,
            master,
            child,
            reader_handle,
            event_rx,
        })
    }

    pub fn write(&self, data: &[u8]) -> Result<()> {
        self.writer
            .lock()
            .write_all(data)
            .map_err(ChronoError::from)
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        self.master
            .lock()
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| ChronoError::Pty(e.to_string()))
    }

    pub fn event_receiver(&self) -> &Receiver<PtyEvent> {
        &self.event_rx
    }
}

pub type PtyEventSender = Sender<PtyEvent>;
