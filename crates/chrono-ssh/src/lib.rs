use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use chrono_core::Result;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshHost {
    pub name: String,
    pub hostname: String,
    pub user: String,
    pub port: u16,
    pub identity_file: Option<PathBuf>,
}

pub trait SshManager: Send + Sync {
    fn list_hosts(&self) -> Vec<SshHost>;
    fn add_host(&mut self, host: SshHost) -> Result<()>;
    fn remove_host(&mut self, name: &str) -> Result<()>;
    fn connect_command(&self, host: &SshHost) -> String;
}

#[derive(Default)]
pub struct LocalSshManager {
    hosts: Vec<SshHost>,
}

impl LocalSshManager {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SshManager for LocalSshManager {
    fn list_hosts(&self) -> Vec<SshHost> {
        self.hosts.clone()
    }

    fn add_host(&mut self, host: SshHost) -> Result<()> {
        self.hosts.push(host);
        Ok(())
    }

    fn remove_host(&mut self, name: &str) -> Result<()> {
        self.hosts.retain(|h| h.name != name);
        Ok(())
    }

    fn connect_command(&self, host: &SshHost) -> String {
        let mut cmd = format!("ssh {}@{}", host.user, host.hostname);
        if host.port != 22 {
            cmd.push_str(&format!(" -p {}", host.port));
        }
        if let Some(key) = &host.identity_file {
            cmd.push_str(&format!(" -i {}", key.display()));
        }
        cmd
    }
}
