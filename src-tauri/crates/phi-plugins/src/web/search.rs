use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use url::Url;

use phi_domain::contracts::provider::SecretRef;
use phi_domain::contracts::web::WebSearchResult;
use phi_i18n as i18n;

const SNIPPET_CHARS: usize = 1_000;
const MAX_RESPONSE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SearchProvider {
    Tavily,
    Searxng,
}

impl SearchProvider {
    pub(super) fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "tavily" => Some(Self::Tavily),
            "searxng" => Some(Self::Searxng),
            _ => None,
        }
    }

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Tavily => "tavily",
            Self::Searxng => "searxng",
        }
    }
}

pub(super) async fn search(
    client: &reqwest::Client,
    provider: SearchProvider,
    endpoint: &str,
    api_key: Option<&SecretRef>,
    query: &str,
    max_results: usize,
    cancel: CancellationToken,
) -> Result<Vec<WebSearchResult>, String> {
    match provider {
        SearchProvider::Tavily => {
            tavily(client, endpoint, api_key, query, max_results, cancel).await
        }
        SearchProvider::Searxng => {
            searxng(client, endpoint, api_key, query, max_results, cancel).await
        }
    }
}

async fn tavily(
    client: &reqwest::Client,
    endpoint: &str,
    api_key: Option<&SecretRef>,
    query: &str,
    max_results: usize,
    cancel: CancellationToken,
) -> Result<Vec<WebSearchResult>, String> {
    let request = client
        .post(search_url(endpoint, super::url::DEFAULT_TAVILY_ENDPOINT))
        .json(&json!({
            "query": query,
            "max_results": max_results,
            "search_depth": "basic",
            "include_answer": false,
            "include_raw_content": false,
        }));
    let request = match api_key {
        Some(key) => request.bearer_auth(key.resolve()?),
        None => request.header("X-Tavily-Access-Mode", "keyless"),
    };
    let value = send_json(request, "Tavily", cancel).await?;
    let results = value
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(|| i18n::t("The search provider returned an invalid response"))?;
    Ok(results
        .iter()
        .filter_map(parse_tavily_result)
        .take(max_results)
        .collect())
}

async fn searxng(
    client: &reqwest::Client,
    endpoint: &str,
    api_key: Option<&SecretRef>,
    query: &str,
    max_results: usize,
    cancel: CancellationToken,
) -> Result<Vec<WebSearchResult>, String> {
    let request = client.get(search_url(endpoint, "")).query(&[
        ("q", query),
        ("format", "json"),
        ("language", "all"),
        ("safesearch", "0"),
    ]);
    let request = match api_key {
        Some(key) => request.bearer_auth(key.resolve()?),
        None => request,
    };
    let value = send_json(request, "SearXNG", cancel).await?;
    let results = value
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(|| i18n::t("The search provider returned an invalid response"))?;
    Ok(results
        .iter()
        .filter_map(parse_searxng_result)
        .take(max_results)
        .collect())
}

async fn send_json(
    request: reqwest::RequestBuilder,
    provider: &str,
    cancel: CancellationToken,
) -> Result<Value, String> {
    let response = tokio::select! {
        result = request.send() => result.map_err(|error| i18n::t_args(
            "The {provider} search request failed: {error}",
            &[("provider", provider.to_string()), ("error", error.to_string())],
        ))?,
        _ = cancel.cancelled() => return Err(i18n::t("Cancelled")),
    };
    let status = response.status();
    let body = super::fetch::read_body(response, MAX_RESPONSE_BYTES, &cancel).await?;
    if !status.is_success() {
        let body = clip(String::from_utf8_lossy(&body), 500);
        return Err(i18n::t_args(
            "The {provider} search request returned {status}: {body}",
            &[
                ("provider", provider.to_string()),
                ("status", status.as_u16().to_string()),
                ("body", body),
            ],
        ));
    }
    serde_json::from_slice(&body).map_err(|error| {
        i18n::t_args(
            "The {provider} search response is not valid JSON: {error}",
            &[
                ("provider", provider.to_string()),
                ("error", error.to_string()),
            ],
        )
    })
}

fn parse_tavily_result(value: &Value) -> Option<WebSearchResult> {
    let url = value.get("url")?.as_str()?.trim().to_string();
    if !is_http_url(&url) {
        return None;
    }
    Some(WebSearchResult {
        title: clip(text(value.get("title")), 300),
        url,
        snippet: clip(text(value.get("content")), SNIPPET_CHARS),
        score: value.get("score").and_then(Value::as_f64),
        published: optional_text(value.get("published_date")),
    })
}

fn parse_searxng_result(value: &Value) -> Option<WebSearchResult> {
    let url = value.get("url")?.as_str()?.trim().to_string();
    if !is_http_url(&url) {
        return None;
    }
    let snippet = value
        .get("content")
        .and_then(Value::as_str)
        .or_else(|| value.get("snippet").and_then(Value::as_str))
        .unwrap_or_default();
    Some(WebSearchResult {
        title: clip(text(value.get("title")), 300),
        url,
        snippet: clip(snippet.to_string(), SNIPPET_CHARS),
        score: value.get("score").and_then(Value::as_f64),
        published: optional_text(value.get("publishedDate"))
            .or_else(|| optional_text(value.get("published_date"))),
    })
}

fn search_url(endpoint: &str, default: &str) -> String {
    let base = if endpoint.trim().is_empty() {
        default
    } else {
        endpoint.trim()
    };
    let base = base.trim_end_matches('/');
    if base.ends_with("/search") {
        base.to_string()
    } else {
        format!("{base}/search")
    }
}

fn is_http_url(value: &str) -> bool {
    Url::parse(value)
        .map(|url| matches!(url.scheme(), "http" | "https"))
        .unwrap_or(false)
}

fn text(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn optional_text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn clip(value: impl Into<String>, max_chars: usize) -> String {
    value.into().chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_provider_names() {
        assert_eq!(
            SearchProvider::parse("TAVILY"),
            Some(SearchProvider::Tavily)
        );
        assert_eq!(
            SearchProvider::parse("searxng"),
            Some(SearchProvider::Searxng)
        );
        assert_eq!(SearchProvider::parse("brave"), None);
    }

    #[test]
    fn builds_search_urls() {
        assert_eq!(
            search_url("", "https://api.tavily.com"),
            "https://api.tavily.com/search"
        );
        assert_eq!(
            search_url("http://localhost:8080/", ""),
            "http://localhost:8080/search"
        );
        assert_eq!(
            search_url("https://example.com/search", ""),
            "https://example.com/search"
        );
    }

    #[test]
    fn drops_non_http_results() {
        let value = json!({
            "title": "Local",
            "url": "file:///etc/passwd",
            "content": "nope"
        });
        assert!(parse_tavily_result(&value).is_none());
    }
}
