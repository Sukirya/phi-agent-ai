use std::path::Path;

use regex::Regex;

pub(crate) fn compile(pattern: &str) -> Vec<Regex> {
    expand_braces(pattern)
        .into_iter()
        .filter_map(|pattern| Regex::new(&to_regex(&pattern)).ok())
        .collect()
}

pub(crate) fn matches_any(patterns: &[Regex], path: &str) -> bool {
    patterns.iter().any(|pattern| pattern.is_match(path))
}

pub(crate) fn slash_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn expand_braces(pattern: &str) -> Vec<String> {
    let Some(open) = pattern.find('{') else {
        return vec![pattern.to_string()];
    };
    let mut depth = 0usize;
    let mut close = None;
    for (offset, character) in pattern[open..].char_indices() {
        match character {
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    close = Some(open + offset);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(close) = close else {
        return vec![pattern.to_string()];
    };
    let prefix = &pattern[..open];
    let body = &pattern[open + 1..close];
    let suffix = &pattern[close + 1..];
    let mut parts: Vec<&str> = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (offset, character) in body.char_indices() {
        match character {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&body[start..offset]);
                start = offset + 1;
            }
            _ => {}
        }
    }
    parts.push(&body[start..]);
    if parts.len() == 1 {
        return expand_braces(suffix)
            .into_iter()
            .map(|expanded| format!("{prefix}{{{}}}{expanded}", parts[0]))
            .collect();
    }
    let mut out = Vec::new();
    for part in parts {
        out.extend(expand_braces(&format!("{prefix}{part}{suffix}")));
    }
    out
}

fn to_regex(pattern: &str) -> String {
    let mut out = String::from("^");
    let characters: Vec<char> = pattern.chars().collect();
    let mut index = 0usize;
    while index < characters.len() {
        match characters[index] {
            '*' => {
                if characters.get(index + 1) == Some(&'*') {
                    index += 2;
                    if characters.get(index) == Some(&'/') {
                        index += 1;
                        out.push_str("(?:[^/]+/)*");
                    } else {
                        out.push_str(".*");
                    }
                } else {
                    out.push_str("[^/]*");
                    index += 1;
                }
            }
            '?' => {
                out.push_str("[^/]");
                index += 1;
            }
            '[' => match character_class(&characters, index) {
                Some((class, next)) => {
                    out.push_str(&class);
                    index = next;
                }
                None => {
                    out.push_str("\\[");
                    index += 1;
                }
            },
            '/' => {
                out.push('/');
                index += 1;
            }
            character => {
                out.push_str(&regex::escape(&character.to_string()));
                index += 1;
            }
        }
    }
    out.push('$');
    out
}

fn character_class(characters: &[char], start: usize) -> Option<(String, usize)> {
    let mut end = start + 1;
    if matches!(characters.get(end), Some(&'!') | Some(&'^')) {
        end += 1;
    }
    if characters.get(end) == Some(&']') {
        end += 1;
    }
    while end < characters.len() && characters[end] != ']' {
        end += 1;
    }
    if end >= characters.len() {
        return None;
    }
    let mut class = String::from("[");
    let mut index = start + 1;
    match characters.get(index) {
        Some('!') => {
            class.push('^');
            index += 1;
        }
        Some('^') => {
            class.push('^');
            index += 1;
        }
        _ => {}
    }
    while index < end {
        let character = characters[index];
        match character {
            '\\' => class.push_str("\\\\"),
            '[' => class.push_str("\\["),
            character => class.push(character),
        }
        index += 1;
    }
    class.push(']');
    Some((class, end + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matches(pattern: &str, path: &str) -> bool {
        matches_any(&compile(pattern), path)
    }

    #[test]
    fn double_star_crosses_directories() {
        assert!(matches("**/*.rs", "src/main.rs"));
        assert!(matches("**/*.rs", "main.rs"));
        assert!(matches("src/**/*.ts", "src/a/b/c.ts"));
        assert!(!matches("src/*.ts", "src/a/b.ts"));
        assert!(matches("*.rs", "main.rs"));
        assert!(!matches("*.rs", "src/main.rs"));
    }

    #[test]
    fn braces_expand_to_alternatives() {
        assert!(matches("src/**/*.{ts,tsx}", "src/a/b.tsx"));
        assert!(matches("*.{js,jsx}", "component.jsx"));
        assert!(!matches("*.{js,jsx}", "component.css"));
    }

    #[test]
    fn question_mark_and_classes() {
        assert!(matches("file?.txt", "file1.txt"));
        assert!(!matches("file?.txt", "file12.txt"));
        assert!(matches("[ab].md", "a.md"));
        assert!(matches("[!ab].md", "c.md"));
        assert!(!matches("[!ab].md", "a.md"));
    }

    #[test]
    fn slash_path_normalizes_windows_separators() {
        assert_eq!(slash_path(Path::new("src\\main.rs")), "src/main.rs");
    }
}
