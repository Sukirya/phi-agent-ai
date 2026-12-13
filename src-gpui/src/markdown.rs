use std::borrow::Cow;

/// Rewrites closed ```` ```math ````, ```` ```latex ````, and ```` ```tex ````
/// fenced blocks into `$$` display math blocks.
pub fn normalize_markdown(source: &str) -> Cow<'_, str> {
    if !source.contains("```") && !source.contains("~~~") {
        return Cow::Borrowed(source);
    }

    let lines: Vec<&str> = source.split_inclusive('\n').collect();
    let mut out = String::with_capacity(source.len() + 16);
    let mut changed = false;
    let mut i = 0;

    while i < lines.len() {
        let raw_line = lines[i];
        let trimmed = raw_line.trim_end_matches(['\r', '\n']);
        if let Some((fence_ch, fence_len, info)) = parse_fence_open(trimmed) {
            let lang = info.split_whitespace().next().unwrap_or("");
            let is_math_fence = lang.eq_ignore_ascii_case("math")
                || lang.eq_ignore_ascii_case("latex")
                || lang.eq_ignore_ascii_case("tex");

            let mut close_idx = None;
            let mut j = i + 1;
            while j < lines.len() {
                let candidate = lines[j].trim_end_matches(['\r', '\n']);
                if is_fence_close(candidate, fence_ch, fence_len) {
                    close_idx = Some(j);
                    break;
                }
                j += 1;
            }

            if is_math_fence {
                if let Some(end) = close_idx {
                    let body: String = lines[i + 1..end].concat();
                    let body_trimmed = body.trim();
                    if !body_trimmed.is_empty() {
                        changed = true;
                        out.push_str("$$\n");
                        out.push_str(body_trimmed);
                        out.push_str("\n$$\n");
                        i = end + 1;
                        continue;
                    }
                }
            }

            let stop = close_idx.map_or(lines.len(), |end| end + 1);
            for line in &lines[i..stop] {
                out.push_str(line);
            }
            i = stop;
            continue;
        }

        out.push_str(raw_line);
        i += 1;
    }

    if changed {
        Cow::Owned(out)
    } else {
        Cow::Borrowed(source)
    }
}

fn parse_fence_open(line: &str) -> Option<(u8, usize, &str)> {
    let stripped = line.trim_start();
    let indent = line.len() - stripped.len();
    if indent > 3 {
        return None;
    }
    let first = *stripped.as_bytes().first()?;
    if first != b'`' && first != b'~' {
        return None;
    }
    let count = stripped.bytes().take_while(|&b| b == first).count();
    if count < 3 {
        return None;
    }
    let info = stripped[count..].trim();
    if first == b'`' && info.contains('`') {
        return None;
    }
    Some((first, count, info))
}

fn is_fence_close(line: &str, ch: u8, min_len: usize) -> bool {
    let stripped = line.trim_start();
    let indent = line.len() - stripped.len();
    if indent > 3 {
        return false;
    }
    let count = stripped.bytes().take_while(|&b| b == ch).count();
    count >= min_len && stripped[count..].trim().is_empty()
}
