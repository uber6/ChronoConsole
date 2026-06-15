use std::io::Write;
use std::process::{Command, Stdio};

pub fn copy_to_clipboard(text: &str) {
    let len = text.len();
    if try_arboard(text)
        || try_pipe_command("wl-copy", text)
        || try_pipe_command_with_args("xclip", &["-selection", "clipboard"], text)
        || try_pipe_command_with_args("xsel", &["--clipboard", "--input"], text)
        || try_wsl_clip(text)
    {
        return;
    }
    tracing::warn!("failed to copy {len} bytes to clipboard");
}

fn try_arboard(text: &str) -> bool {
    arboard::Clipboard::new()
        .ok()
        .and_then(|mut clipboard| clipboard.set_text(text.to_string()).ok())
        .is_some()
}

fn try_pipe_command(program: &str, text: &str) -> bool {
    try_pipe_command_with_args(program, &[], text)
}

fn try_pipe_command_with_args(program: &str, args: &[&str], text: &str) -> bool {
    let Ok(mut child) = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let Some(stdin) = child.stdin.as_mut() else {
        return false;
    };
    if stdin.write_all(text.as_bytes()).is_err() || stdin.flush().is_err() {
        return false;
    }
    child.wait().ok().is_some_and(|status| status.success())
}

fn try_wsl_clip(text: &str) -> bool {
    let Ok(mut child) = Command::new("cmd.exe")
        .args(["/c", "clip"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let Some(stdin) = child.stdin.as_mut() else {
        return false;
    };
    if stdin.write_all(text.as_bytes()).is_err() || stdin.flush().is_err() {
        return false;
    }
    child.wait().ok().is_some_and(|status| status.success())
}
