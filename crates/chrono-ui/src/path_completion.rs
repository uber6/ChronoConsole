use std::fs;
use std::path::{Path, PathBuf};

const MAX_CANDIDATES: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenSpan {
    pub start: usize,
    pub end: usize,
    pub token: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    pub is_dir: bool,
}

/// Returns the last whitespace-delimited token when the cursor is at end of input.
pub fn path_token_at_end(input: &str) -> Option<TokenSpan> {
    if input.is_empty() {
        return None;
    }

    if input.ends_with('"') {
        let start = input[..input.len() - 1].rfind('"')?;
        let token = input[start + 1..input.len() - 1].to_string();
        return Some(TokenSpan {
            start: start + 1,
            end: input.len() - 1,
            token,
        });
    }

    let trimmed_end = input.len();
    let before = input[..trimmed_end].trim_end();
    if before.is_empty() {
        return None;
    }

    let last_space = before.rfind(|c: char| c.is_whitespace()).map(|i| i + 1).unwrap_or(0);
    let token = before[last_space..].to_string();
    if token.is_empty() {
        return None;
    }

    Some(TokenSpan {
        start: last_space,
        end: trimmed_end,
        token,
    })
}

pub fn is_path_like(token: &str) -> bool {
    token == "."
        || token == ".."
        || token.starts_with("./")
        || token.starts_with("../")
        || token.starts_with("~/")
        || token.starts_with('/')
        || token.contains('/')
}

/// Resolve the directory to list and the filename prefix to filter by.
pub fn resolve_base(cwd: &Path, token: &str) -> Option<(PathBuf, String)> {
    if token == "." {
        return Some((cwd.to_path_buf(), String::new()));
    }
    if token == ".." {
        return Some((cwd.parent()?.to_path_buf(), String::new()));
    }
    if token == "/" {
        return Some((PathBuf::from("/"), String::new()));
    }
    if token == "~/" {
        return Some((dirs::home_dir()?, String::new()));
    }

    let expanded = expand_tilde(token)?;
    let path = PathBuf::from(&expanded);

    if token.ends_with('/') || path.is_dir() {
        let dir = if path.is_absolute() {
            path
        } else {
            cwd.join(path)
        };
        return Some((dir, String::new()));
    }

    let parent = if path.is_absolute() {
        path.parent()?.to_path_buf()
    } else {
        cwd.join(path.parent().unwrap_or(Path::new("")))
    };

    let prefix = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();

    Some((parent, prefix))
}

pub fn list_candidates(
    base_dir: &Path,
    prefix: &str,
    show_hidden: bool,
) -> Vec<CompletionItem> {
    let entries = match fs::read_dir(base_dir) {
        Ok(entries) => entries,
        Err(_) => return Vec::new(),
    };

    let mut items: Vec<CompletionItem> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let file_name = entry.file_name().to_string_lossy().to_string();
            if file_name == "." || file_name == ".." {
                return None;
            }
            if !show_hidden && file_name.starts_with('.') {
                return None;
            }
            if !prefix.is_empty() && !file_name.starts_with(prefix) {
                return None;
            }
            let file_type = entry.file_type().ok()?;
            Some(CompletionItem {
                label: file_name,
                is_dir: file_type.is_dir(),
            })
        })
        .collect();

    items.sort_by(|a, b| {
        match (a.is_dir, b.is_dir) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.label.cmp(&b.label),
        }
    });

    items.truncate(MAX_CANDIDATES);
    items
}

pub fn apply_completion(input: &str, span: &TokenSpan, item: &CompletionItem) -> String {
    let command_prefix = &input[..span.start];
    let quoted = span.start > 0 && input.as_bytes().get(span.start - 1) == Some(&b'"');
    apply_completion_with_prefix(command_prefix, &span.token, item, quoted)
}

pub fn apply_completion_with_prefix(
    command_prefix: &str,
    token: &str,
    item: &CompletionItem,
    quoted: bool,
) -> String {
    let mut suffix = item.label.clone();
    if item.is_dir {
        suffix.push('/');
    }

    let parent_part = token_parent_prefix(token);
    let completed = if parent_part.is_empty() {
        suffix
    } else {
        format!("{parent_part}{suffix}")
    };

    if quoted {
        format!("{command_prefix}\"{completed}\"")
    } else {
        format!("{command_prefix}{completed}")
    }
}

fn token_parent_prefix(token: &str) -> &str {
    if let Some(idx) = token.rfind('/') {
        &token[..=idx]
    } else {
        ""
    }
}

fn expand_tilde(token: &str) -> Option<String> {
    if let Some(rest) = token.strip_prefix("~/") {
        let home = dirs::home_dir()?;
        Some(format!("{}/{}", home.display(), rest))
    } else if token == "~" {
        Some(dirs::home_dir()?.display().to_string())
    } else {
        Some(token.to_string())
    }
}

pub fn show_hidden_files(token: &str) -> bool {
    if token.ends_with('/') {
        return true;
    }
    token.starts_with('.')
        || token
            .rsplit('/')
            .next()
            .is_some_and(|p| !p.is_empty() && p.starts_with('.'))
}

pub fn candidates_for_input(cwd: &Path, input: &str) -> Option<(TokenSpan, Vec<CompletionItem>)> {
    let span = path_token_at_end(input)?;
    if !is_path_like(&span.token) {
        return None;
    }
    let (base_dir, prefix) = resolve_base(cwd, &span.token)?;
    let show_hidden = show_hidden_files(&span.token);
    let items = list_candidates(&base_dir, &prefix, show_hidden);
    if items.is_empty() {
        None
    } else {
        Some((span, items))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::Mutex;

    static TEST_DIR_LOCK: Mutex<()> = Mutex::new(());

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("chrono_completion_{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn extracts_last_token() {
        let span = path_token_at_end("git status ./sr").unwrap();
        assert_eq!(span.token, "./sr");
        assert_eq!(span.start, 11);
    }

    #[test]
    fn extracts_quoted_token() {
        let span = path_token_at_end(r#"vim "./my fi""#).unwrap();
        assert_eq!(span.token, "./my fi");
    }

    #[test]
    fn path_like_detection() {
        assert!(is_path_like("."));
        assert!(is_path_like(".."));
        assert!(is_path_like("./foo"));
        assert!(is_path_like("/etc"));
        assert!(is_path_like("~/Doc"));
        assert!(!is_path_like("git"));
    }

    #[test]
    fn apply_completion_preserves_command_prefix() {
        let span = path_token_at_end("ls -al ./").unwrap();
        let item = CompletionItem {
            label: ".cursor".into(),
            is_dir: true,
        };
        assert_eq!(
            apply_completion("ls -al ./", &span, &item),
            "ls -al ./.cursor/"
        );
    }

    #[test]
    fn apply_completion_adds_trailing_slash_for_dirs() {
        let span = TokenSpan {
            start: 3,
            end: 6,
            token: "./s".into(),
        };
        let item = CompletionItem {
            label: "src".into(),
            is_dir: true,
        };
        assert_eq!(apply_completion("ls ./s", &span, &item), "ls ./src/");
    }

    #[test]
    fn shows_hidden_when_listing_directory() {
        let _guard = TEST_DIR_LOCK.lock().unwrap();
        let dir = temp_dir("hidden_dir");
        fs::write(dir.join(".hidden"), "").unwrap();
        fs::write(dir.join("visible.txt"), "").unwrap();

        assert!(show_hidden_files("./"));
        let items = list_candidates(&dir, "", true);
        assert!(items.iter().any(|i| i.label == ".hidden"));
        let items = list_candidates(&dir, "", false);
        assert!(!items.iter().any(|i| i.label == ".hidden"));
    }

    #[test]
    fn excludes_dot_entries() {
        let _guard = TEST_DIR_LOCK.lock().unwrap();
        let dir = temp_dir("dots");
        fs::write(dir.join("visible.txt"), "").unwrap();
        let items = list_candidates(&dir, "", true);
        assert!(!items.iter().any(|i| i.label == "."));
        assert!(!items.iter().any(|i| i.label == ".."));
        assert!(items.iter().any(|i| i.label == "visible.txt"));
    }

    #[test]
    fn lists_and_filters_candidates() {
        let _guard = TEST_DIR_LOCK.lock().unwrap();
        let dir = temp_dir("list");
        fs::write(dir.join("alpha.txt"), "").unwrap();
        fs::create_dir(dir.join("beta")).unwrap();
        fs::write(dir.join(".hidden"), "").unwrap();

        let all = list_candidates(&dir, "", false);
        assert_eq!(all.len(), 2);
        assert!(all[0].is_dir);
        assert_eq!(all[0].label, "beta");

        let filtered = list_candidates(&dir, "a", false);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].label, "alpha.txt");

        let hidden = list_candidates(&dir, ".", true);
        assert!(hidden.iter().any(|i| i.label == ".hidden"));
    }

    #[test]
    fn resolve_base_relative_to_cwd() {
        let _guard = TEST_DIR_LOCK.lock().unwrap();
        let cwd = temp_dir("cwd");
        fs::create_dir(cwd.join("sub")).unwrap();
        let (base, prefix) = resolve_base(&cwd, "./su").unwrap();
        assert_eq!(base, cwd);
        assert_eq!(prefix, "su");
        let items = list_candidates(&base, &prefix, false);
        assert_eq!(items[0].label, "sub");
    }
}
