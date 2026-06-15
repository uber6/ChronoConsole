use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use chrono_core::{ChronoError, Result};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShellConfig {
    pub program: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FontConfig {
    pub family: String,
    pub size: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeConfig {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeybindingsConfig {
    #[serde(default = "default_new_tab")]
    pub new_tab: String,
    #[serde(default = "default_split_vertical")]
    pub split_vertical: String,
    #[serde(default = "default_split_horizontal")]
    pub split_horizontal: String,
    #[serde(default = "default_focus_next")]
    pub focus_next_pane: String,
    #[serde(default = "default_command_palette")]
    pub command_palette: String,
    #[serde(default = "default_search")]
    pub search_blocks: String,
}

fn default_new_tab() -> String {
    "Ctrl+Shift+T".into()
}
fn default_split_vertical() -> String {
    "Ctrl+Shift+D".into()
}
fn default_split_horizontal() -> String {
    "Ctrl+Shift+E".into()
}
fn default_focus_next() -> String {
    "Ctrl+Tab".into()
}
fn default_command_palette() -> String {
    "Ctrl+Shift+P".into()
}
fn default_search() -> String {
    "Ctrl+Shift+F".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerformanceConfig {
    #[serde(default = "default_output_cap_kb")]
    pub block_output_cap_kb: usize,
    #[serde(default = "default_live_grid_rows")]
    pub live_grid_row_cap: usize,
}

fn default_output_cap_kb() -> usize {
    512
}
fn default_live_grid_rows() -> usize {
    10_000
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub shell: ShellConfig,
    pub font: FontConfig,
    pub theme: ThemeConfig,
    pub keybindings: KeybindingsConfig,
    #[serde(default)]
    pub performance: PerformanceConfig,
    #[serde(default)]
    pub classic_mode: bool,
}

impl Default for PerformanceConfig {
    fn default() -> Self {
        Self {
            block_output_cap_kb: default_output_cap_kb(),
            live_grid_row_cap: default_live_grid_rows(),
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into());
        Self {
            shell: ShellConfig {
                program: shell,
                args: vec!["-l".into()],
            },
            font: FontConfig {
                family: "JetBrains Mono".into(),
                size: 14.0,
            },
            theme: ThemeConfig {
                name: "chrono-dark".into(),
            },
            keybindings: KeybindingsConfig {
                new_tab: default_new_tab(),
                split_vertical: default_split_vertical(),
                split_horizontal: default_split_horizontal(),
                focus_next_pane: default_focus_next(),
                command_palette: default_command_palette(),
                search_blocks: default_search(),
            },
            performance: PerformanceConfig::default(),
            classic_mode: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ThemeTokens {
    pub background: String,
    pub foreground: String,
    pub accent: String,
    pub block_header: String,
    pub block_border: String,
    pub input_background: String,
    pub success: String,
    pub error: String,
}

pub fn theme_tokens(name: &str) -> ThemeTokens {
    match name {
        "chrono-light" => ThemeTokens {
            background: "#f5f5f5".into(),
            foreground: "#1a1a1a".into(),
            accent: "#0066cc".into(),
            block_header: "#e8e8e8".into(),
            block_border: "#cccccc".into(),
            input_background: "#ffffff".into(),
            success: "#22863a".into(),
            error: "#cb2431".into(),
        },
        _ => ThemeTokens {
            background: "#1e1e1e".into(),
            foreground: "#d4d4d4".into(),
            accent: "#569cd6".into(),
            block_header: "#2d2d2d".into(),
            block_border: "#3c3c3c".into(),
            input_background: "#252526".into(),
            success: "#4ec9b0".into(),
            error: "#f44747".into(),
        },
    }
}

pub struct ConfigManager {
    path: PathBuf,
    config: AppConfig,
}

impl ConfigManager {
    pub fn default_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("~/.config"))
            .join("chrono-console")
            .join("config.toml")
    }

    pub fn load() -> Result<Self> {
        let path = Self::default_path();
        Self::load_from(&path)
    }

    pub fn load_from(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let config = if path.exists() {
            let content = fs::read_to_string(&path)
                .map_err(|e| ChronoError::Config(e.to_string()))?;
            let mut parsed: AppConfig = toml::from_str(&content)
                .map_err(|e| ChronoError::Config(e.to_string()))?;
            merge_defaults(&mut parsed);
            parsed
        } else {
            AppConfig::default()
        };
        Ok(Self { path, config })
    }

    pub fn config(&self) -> &AppConfig {
        &self.config
    }

    pub fn theme(&self) -> ThemeTokens {
        theme_tokens(&self.config.theme.name)
    }

    pub fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(ChronoError::from)?;
        }
        let content = toml::to_string_pretty(&self.config)
            .map_err(|e| ChronoError::Config(e.to_string()))?;
        fs::write(&self.path, content).map_err(ChronoError::from)
    }

    pub fn ensure_default_file(&self) -> Result<()> {
        if !self.path.exists() {
            self.save()?;
        }
        Ok(())
    }
}

fn merge_defaults(config: &mut AppConfig) {
    if config.shell.program.is_empty() {
        config.shell.program = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into());
    }
    if config.font.family.is_empty() {
        config.font.family = "JetBrains Mono".into();
    }
    if config.font.size <= 0.0 {
        config.font.size = 14.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_minimal_toml() {
        let toml_str = r#"
[shell]
program = "/bin/zsh"
args = ["-l"]

[font]
family = "Fira Code"
size = 16.0

[theme]
name = "chrono-light"

[keybindings]
new_tab = "Ctrl+T"
"#;
        let config: AppConfig = toml::from_str(toml_str).unwrap();
        assert_eq!(config.shell.program, "/bin/zsh");
        assert_eq!(config.font.family, "Fira Code");
        assert_eq!(config.theme.name, "chrono-light");
    }

    #[test]
    fn defaults_merge_on_empty_shell() {
        let mut config = AppConfig::default();
        config.shell.program.clear();
        merge_defaults(&mut config);
        assert!(!config.shell.program.is_empty());
    }

    #[test]
    fn dark_theme_tokens() {
        let tokens = theme_tokens("chrono-dark");
        assert_eq!(tokens.background, "#1e1e1e");
    }
}
