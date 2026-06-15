pub fn matches_binding(binding: &str, key: &str, ctrl: bool, shift: bool) -> bool {
    let normalized = binding
        .replace("Ctrl+", "ctrl+")
        .replace("Shift+", "shift+")
        .to_lowercase();

    let mut parts = normalized.split('+');
    let want_ctrl = parts.any(|p| p == "ctrl");
    let want_shift = parts.any(|p| p == "shift");
    let key_part = parts
        .filter(|p| *p != "ctrl" && *p != "shift")
        .collect::<Vec<_>>()
        .join("+");

    ctrl == want_ctrl && shift == want_shift && key.to_lowercase() == key_part
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_ctrl_shift_t() {
        assert!(matches_binding("Ctrl+Shift+T", "t", true, true));
        assert!(!matches_binding("Ctrl+Shift+T", "t", true, false));
    }
}
