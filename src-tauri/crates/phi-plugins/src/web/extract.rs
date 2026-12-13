use url::Url;

use phi_i18n as i18n;

const MAX_TITLE_CHARS: usize = 300;
const CHARSET_SNIFF_BYTES: usize = 2_048;

pub(super) fn render(
    body: &[u8],
    content_type: &str,
    base: &Url,
) -> Result<(String, String), String> {
    let mime = mime_of(content_type);
    if mime.is_empty() || mime == "text/html" || mime == "application/xhtml+xml" {
        let html = decode(body, content_type);
        return Ok(html_to_markdown(&html, base));
    }
    match mime.as_str() {
        "text/plain" | "text/markdown" | "text/csv" | "application/json" | "application/xml"
        | "text/xml" => Ok((String::new(), decode(body, content_type))),
        "application/pdf" => {
            let text = pdf_extract::extract_text_from_mem(body).map_err(|error| {
                i18n::t_args(
                    "Failed to extract text from the PDF: {error}",
                    &[("error", error.to_string())],
                )
            })?;
            Ok((String::new(), text))
        }
        other => Err(i18n::t_args(
            "Unsupported content type: {content_type}",
            &[("content_type", other.to_string())],
        )),
    }
}

fn html_to_markdown(html: &str, base: &Url) -> (String, String) {
    let article = dom_smoothie::Readability::new(
        html,
        Some(base.as_str()),
        Some(dom_smoothie::Config::default()),
    )
    .ok()
    .and_then(|mut readability| readability.parse().ok());
    let (title, content_html) = match article {
        Some(article) => (article.title, article.content.to_string()),
        None => (String::new(), html.to_string()),
    };
    let markdown = htmd::HtmlToMarkdown::builder()
        .skip_tags(vec![
            "script", "style", "noscript", "iframe", "object", "embed",
        ])
        .build()
        .convert(content_html.as_str())
        .unwrap_or(content_html);
    (clip(title.trim(), MAX_TITLE_CHARS), normalize(&markdown))
}

fn mime_of(content_type: &str) -> String {
    content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

fn decode(body: &[u8], content_type: &str) -> String {
    let label = charset_of(content_type).or_else(|| sniff_charset(body));
    let encoding = label
        .as_deref()
        .and_then(|label| encoding_rs::Encoding::for_label(label.as_bytes()))
        .unwrap_or(encoding_rs::UTF_8);
    let (text, _, _) = encoding.decode(body);
    text.into_owned()
}

fn charset_of(content_type: &str) -> Option<String> {
    content_type.split(';').skip(1).find_map(|part| {
        let part = part.trim();
        part.strip_prefix("charset=")
            .map(|value| value.trim().trim_matches('"').to_string())
    })
}

fn sniff_charset(body: &[u8]) -> Option<String> {
    let head = &body[..body.len().min(CHARSET_SNIFF_BYTES)];
    let text = String::from_utf8_lossy(head).to_ascii_lowercase();
    let index = text.find("charset=")?;
    let value: String = text[index + "charset=".len()..]
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
        .collect();
    (!value.is_empty()).then_some(value)
}

fn normalize(text: &str) -> String {
    let mut out = String::new();
    let mut blank = 0;
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            blank += 1;
            if blank > 2 {
                continue;
            }
        } else {
            blank = 0;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

fn clip(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url() -> Url {
        Url::parse("https://example.com/article").unwrap()
    }

    #[test]
    fn extracts_readable_markdown() {
        let html = "<html><head><title>Example</title></head><body>\
            <nav>Menu</nav><article><h1>Title</h1>\
            <p>Hello <a href=\"/docs\">docs</a>.</p></article>\
            <script>alert(1)</script></body></html>";
        let (title, content) = render(html.as_bytes(), "text/html; charset=utf-8", &url()).unwrap();
        assert_eq!(title, "Example");
        assert!(content.contains("Title"));
        assert!(content.contains("Hello"));
        assert!(!content.contains("alert"));
    }

    #[test]
    fn passes_plain_text_through() {
        let (title, content) = render(b"hello", "text/plain", &url()).unwrap();
        assert!(title.is_empty());
        assert_eq!(content, "hello");
    }

    #[test]
    fn rejects_binary_content() {
        assert!(render(b"\x00\x01", "image/png", &url()).is_err());
    }
}
