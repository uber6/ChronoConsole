use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use chrono_core::{Block, BlockId, BlockOutput, BlockStatus, Result, SessionId, TabId};
use rusqlite::{Connection, params};
use zstd::stream::{decode_all, encode_all};

pub struct BlockStore {
    conn: Connection,
}

impl BlockStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        if let Some(parent) = path.as_ref().parent() {
            std::fs::create_dir_all(parent).map_err(chrono_core::ChronoError::from)?;
        }
        let conn = Connection::open(path.as_ref())
            .map_err(|e| chrono_core::ChronoError::Storage(e.to_string()))?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    pub fn default_path() -> PathBuf {
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("~/.local/share"))
            .join("chrono-console")
            .join("history.sqlite")
    }

    fn migrate(&self) -> Result<()> {
        self.conn
            .execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS sessions (
                    id TEXT PRIMARY KEY,
                    shell TEXT NOT NULL,
                    cwd TEXT NOT NULL,
                    created_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS tabs (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    created_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS blocks (
                    id TEXT PRIMARY KEY,
                    session_id TEXT NOT NULL,
                    tab_id TEXT,
                    command TEXT NOT NULL,
                    cwd TEXT NOT NULL,
                    shell TEXT NOT NULL,
                    exit_code INTEGER,
                    started_at TEXT NOT NULL,
                    finished_at TEXT,
                    output_blob BLOB NOT NULL,
                    output_format TEXT NOT NULL,
                    status TEXT NOT NULL,
                    FOREIGN KEY(session_id) REFERENCES sessions(id)
                );

                CREATE VIRTUAL TABLE IF NOT EXISTS blocks_fts USING fts5(
                    block_id UNINDEXED,
                    command,
                    output_text,
                    content='',
                    contentless_delete=1
                );
                "#,
            )
            .map_err(|e| chrono_core::ChronoError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn upsert_session(&self, session_id: SessionId, shell: &str, cwd: &str) -> Result<()> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO sessions (id, shell, cwd, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![
                    session_id.to_string(),
                    shell,
                    cwd,
                    Utc::now().to_rfc3339()
                ],
            )
            .map_err(|e| chrono_core::ChronoError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn save_block(
        &self,
        session_id: SessionId,
        tab_id: Option<TabId>,
        block: &Block,
    ) -> Result<()> {
        let compressed = encode_all(block.output.data.as_slice(), 3)
            .map_err(|e| chrono_core::ChronoError::Storage(e.to_string()))?;
        let format = match block.output.format {
            chrono_core::OutputFormat::Ansi => "ansi",
            chrono_core::OutputFormat::CellsV1 => "cells_v1",
        };
        let status = format!("{:?}", block.status);

        self.conn
            .execute(
                r#"INSERT OR REPLACE INTO blocks
                (id, session_id, tab_id, command, cwd, shell, exit_code, started_at, finished_at,
                 output_blob, output_format, status)
                VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)"#,
                params![
                    block.id.to_string(),
                    session_id.to_string(),
                    tab_id.map(|t| t.to_string()),
                    block.command,
                    block.cwd.to_string_lossy().to_string(),
                    block.shell,
                    block.exit_code,
                    block.started_at.to_rfc3339(),
                    block.finished_at.map(|t| t.to_rfc3339()),
                    compressed,
                    format,
                    status,
                ],
            )
            .map_err(|e| chrono_core::ChronoError::Storage(e.to_string()))?;

        let output_text = block.output.as_text();
        self.conn
            .execute(
                "INSERT INTO blocks_fts (block_id, command, output_text) VALUES (?1, ?2, ?3)",
                params![block.id.to_string(), block.command, output_text],
            )
            .map_err(|e| chrono_core::ChronoError::Storage(e.to_string()))?;

        Ok(())
    }

    pub fn load_blocks_for_session(&self, session_id: SessionId) -> Result<Vec<Block>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, command, cwd, shell, exit_code, started_at, finished_at,
                        output_blob, output_format, status
                 FROM blocks WHERE session_id = ?1 ORDER BY started_at ASC",
            )
            .map_err(|e| chrono_core::ChronoError::Storage(e.to_string()))?;

        let blocks = stmt
            .query_map(params![session_id.to_string()], block_from_row)
            .map_err(|e| chrono_core::ChronoError::Storage(e.to_string()))?
            .filter_map(|r| r.ok())
            .collect();

        Ok(blocks)
    }

    pub fn search_blocks(&self, query: &str, limit: usize) -> Result<Vec<BlockId>> {
        let pattern = format!("%{query}%");
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id FROM blocks WHERE command LIKE ?1 LIMIT ?2",
            )
            .map_err(|e| chrono_core::ChronoError::Storage(e.to_string()))?;

        let ids = stmt
            .query_map(params![pattern, limit as i64], |row| {
                let id: String = row.get(0)?;
                Ok(parse_block_id(&id))
            })
            .map_err(|e| chrono_core::ChronoError::Storage(e.to_string()))?
            .filter_map(|r| r.ok())
            .collect();

        Ok(ids)
    }

    pub fn get_block(&self, block_id: BlockId) -> Result<Option<Block>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, command, cwd, shell, exit_code, started_at, finished_at,
                        output_blob, output_format, status
                 FROM blocks WHERE id = ?1",
            )
            .map_err(|e| chrono_core::ChronoError::Storage(e.to_string()))?;

        let mut rows = stmt
            .query_map(params![block_id.to_string()], block_from_row)
            .map_err(|e| chrono_core::ChronoError::Storage(e.to_string()))?;

        Ok(rows.next().transpose().map_err(|e| {
            chrono_core::ChronoError::Storage(e.to_string())
        })?)
    }
}

fn block_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Block> {
    let id_str: String = row.get(0)?;
    let output_blob: Vec<u8> = row.get(7)?;
    let output_format: String = row.get(8)?;
    let decompressed = decode_all(output_blob.as_slice()).unwrap_or(output_blob);
    let format = if output_format == "cells_v1" {
        chrono_core::OutputFormat::CellsV1
    } else {
        chrono_core::OutputFormat::Ansi
    };
    let status_str: String = row.get(9)?;
    let status = parse_status(&status_str);
    let started_at: String = row.get(5)?;
    let finished_at: Option<String> = row.get(6)?;

    Ok(Block {
        id: parse_block_id(&id_str),
        command: row.get(1)?,
        cwd: row.get::<_, String>(2)?.into(),
        shell: row.get(3)?,
        exit_code: row.get(4)?,
        started_at: DateTime::parse_from_rfc3339(&started_at)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now()),
        finished_at: finished_at.and_then(|s| {
            DateTime::parse_from_rfc3339(&s)
                .ok()
                .map(|d| d.with_timezone(&Utc))
        }),
        output: BlockOutput {
            format,
            data: decompressed,
        },
        status,
    })
}

fn parse_block_id(s: &str) -> BlockId {
    BlockId::from_str(s).unwrap_or_default()
}

fn parse_status(s: &str) -> BlockStatus {
    match s {
        "InputReady" => BlockStatus::InputReady,
        "Running" => BlockStatus::Running,
        "Finished" => BlockStatus::Finished,
        _ => BlockStatus::Prompt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_core::BlockOutput;

    fn temp_db() -> (BlockStore, PathBuf) {
        let path = std::env::temp_dir().join(format!("chrono-test-{}.sqlite", uuid_simple()));
        let _ = std::fs::remove_file(&path);
        let store = BlockStore::open(&path).unwrap();
        (store, path)
    }

    fn uuid_simple() -> u64 {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos() as u64
    }

    #[test]
    fn round_trip_block() {
        let (store, path) = temp_db();
        let session_id = SessionId::new();
        store.upsert_session(session_id, "bash", "/home").unwrap();

        let mut block = Block::new("bash", "/home");
        block.command = "echo hello".into();
        block.exit_code = Some(0);
        block.finished_at = Some(Utc::now());
        block.output = BlockOutput::ansi(b"hello\n".to_vec());
        block.status = BlockStatus::Finished;

        store.save_block(session_id, None, &block).unwrap();
        let loaded = store.load_blocks_for_session(session_id).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].command, "echo hello");
        assert!(loaded[0].output.as_text().contains("hello"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn search_finds_command() {
        let (store, path) = temp_db();
        let session_id = SessionId::new();
        store.upsert_session(session_id, "zsh", "/tmp").unwrap();

        let mut block = Block::new("zsh", "/tmp");
        block.command = "cargo build".into();
        block.output = BlockOutput::ansi(b"Compiling...\n".to_vec());
        block.status = BlockStatus::Finished;
        store.save_block(session_id, None, &block).unwrap();

        let results = store.search_blocks("cargo", 10).unwrap();
        assert_eq!(results.len(), 1);
        let _ = std::fs::remove_file(path);
    }
}
