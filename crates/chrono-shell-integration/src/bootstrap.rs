use std::fs;
use std::path::PathBuf;

pub const BOOTSTRAP_BASH: &str = include_str!("../../../assets/bootstrap.bash");
pub const BOOTSTRAP_ZSH: &str = include_str!("../../../assets/bootstrap.zsh");
pub const BOOTSTRAP_FISH: &str = include_str!("../../../assets/bootstrap.fish");

#[derive(Debug, Clone, Default)]
pub struct ShellLaunch {
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

pub fn bootstrap_for_shell(shell: &str) -> Option<&'static str> {
    if shell.contains("zsh") {
        Some(BOOTSTRAP_ZSH)
    } else if shell.contains("bash") {
        Some(BOOTSTRAP_BASH)
    } else if shell.contains("fish") {
        Some(BOOTSTRAP_FISH)
    } else {
        None
    }
}

pub fn shell_launch_config(shell: &str) -> ShellLaunch {
    let Some(bootstrap_src) = bootstrap_for_shell(shell) else {
        return ShellLaunch::default();
    };

    let base = data_dir();
    let _ = fs::create_dir_all(&base);

    if shell.contains("bash") {
        let bootstrap_path = base.join("bootstrap.bash");
        let _ = fs::write(&bootstrap_path, bootstrap_src);
        let rc_path = base.join("bashrc");
        let rc_content = format!(
            "source \"{}\"\n[[ -f \"$HOME/.bashrc\" ]] && source \"$HOME/.bashrc\"\n",
            bootstrap_path.display()
        );
        let _ = fs::write(&rc_path, rc_content);
        ShellLaunch {
            args: vec![
                "--rcfile".into(),
                rc_path.to_string_lossy().into_owned(),
            ],
            env: vec![],
        }
    } else if shell.contains("zsh") {
        let bootstrap_path = base.join("bootstrap.zsh");
        let _ = fs::write(&bootstrap_path, bootstrap_src);
        let zdotdir = base.join("zdotdir");
        let _ = fs::create_dir_all(&zdotdir);
        let zshrc = format!(
            "source \"{}\"\n[[ -f \"$HOME/.zshrc\" ]] && source \"$HOME/.zshrc\"\n",
            bootstrap_path.display()
        );
        let _ = fs::write(zdotdir.join(".zshrc"), zshrc);
        ShellLaunch {
            args: vec![],
            env: vec![(
                "ZDOTDIR".into(),
                zdotdir.to_string_lossy().into_owned(),
            )],
        }
    } else if shell.contains("fish") {
        let bootstrap_path = base.join("bootstrap.fish");
        let _ = fs::write(&bootstrap_path, bootstrap_src);
        ShellLaunch {
            args: vec![
                "-C".into(),
                format!("source '{}'", bootstrap_path.display()),
            ],
            env: vec![],
        }
    } else {
        ShellLaunch::default()
    }
}

fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("chrono-console")
}
