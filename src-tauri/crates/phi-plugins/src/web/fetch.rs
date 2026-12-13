use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use tokio_util::sync::CancellationToken;

use phi_domain::contracts::web::WebFetchResponse;
use phi_i18n as i18n;

use super::extract;
use super::url;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_REDIRECTS: usize = 5;
const MAX_ERROR_BODY_CHARS: usize = 500;

pub(super) fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= MAX_REDIRECTS {
                return attempt.error("too many redirects");
            }
            let next = attempt.url();
            if !matches!(next.scheme(), "http" | "https") {
                return attempt.error("blocked redirect scheme");
            }
            if !next.username().is_empty() || next.password().is_some() {
                return attempt.error("blocked redirect credentials");
            }
            if let Some(previous) = attempt.previous().last()
                && previous.scheme() == "https"
                && next.scheme() == "http"
            {
                return attempt.error("blocked https downgrade");
            }
            if let Some(host) = next.host_str()
                && url::is_blocked_hostname(host)
            {
                return attempt.error("blocked redirect host");
            }
            attempt.follow()
        }))
        .dns_resolver(Arc::new(SafeResolver))
        .no_proxy()
        .user_agent(user_agent())
        .build()
        .map_err(|error| {
            i18n::t_args(
                "Failed to initialize the web fetch client: {error}",
                &[("error", error.to_string())],
            )
        })
}

pub(super) fn user_agent() -> String {
    format!("phi-agent/{}", env!("CARGO_PKG_VERSION"))
}

pub(super) async fn fetch(
    client: &reqwest::Client,
    input: &str,
    max_bytes: u64,
    timeout: Duration,
    max_chars: usize,
    start_index: usize,
    cancel: CancellationToken,
) -> Result<WebFetchResponse, String> {
    let requested = url::validate_fetch_url(input)?;
    let response = tokio::select! {
        result = client
            .get(requested.clone())
            .timeout(timeout)
            .header(
                ACCEPT,
                "text/html,application/xhtml+xml,application/json;q=0.9,text/plain;q=0.9,application/xml;q=0.8,text/markdown;q=0.8,*/*;q=0.1",
            )
            .send() => result.map_err(|error| i18n::t_args(
                "Failed to fetch {url}: {error}",
                &[("url", requested.to_string()), ("error", error.to_string())],
            ))?,
        _ = cancel.cancelled() => return Err(i18n::t("Cancelled")),
    };
    let status = response.status();
    let final_url = response.url().clone();
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let body = read_body(response, max_bytes, &cancel).await?;
    if !status.is_success() {
        let body = String::from_utf8_lossy(&body);
        let body: String = body.chars().take(MAX_ERROR_BODY_CHARS).collect();
        return Err(i18n::t_args(
            "The page returned {status}: {body}",
            &[("status", status.as_u16().to_string()), ("body", body)],
        ));
    }
    let (title, content) = {
        let content_type = content_type.clone();
        let final_url = final_url.clone();
        tokio::task::spawn_blocking(move || extract::render(&body, &content_type, &final_url))
            .await
            .map_err(|error| {
                i18n::t_args(
                    "Failed to extract the page: {error}",
                    &[("error", error.to_string())],
                )
            })??
    };
    if cancel.is_cancelled() {
        return Err(i18n::t("Cancelled"));
    }
    let total_chars = content.chars().count();
    let start_index = start_index.min(total_chars);
    let content: String = content.chars().skip(start_index).take(max_chars).collect();
    let end = start_index + content.chars().count();
    let truncated = end < total_chars;
    Ok(WebFetchResponse {
        url: requested.to_string(),
        final_url: final_url.to_string(),
        status: status.as_u16(),
        content_type,
        title,
        content,
        total_chars,
        start_index,
        truncated,
        next_start_index: truncated.then_some(end),
    })
}

pub(super) async fn read_body(
    mut response: reqwest::Response,
    max_bytes: u64,
    cancel: &CancellationToken,
) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    loop {
        let chunk = tokio::select! {
            result = response.chunk() => result.map_err(|error| i18n::t_args(
                "Failed to read the response: {error}",
                &[("error", error.to_string())],
            ))?,
            _ = cancel.cancelled() => return Err(i18n::t("Cancelled")),
        };
        let Some(chunk) = chunk else {
            break;
        };
        if body.len() as u64 + chunk.len() as u64 > max_bytes {
            return Err(i18n::t_args(
                "The response is too large (max {max} bytes)",
                &[("max", max_bytes.to_string())],
            ));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

struct SafeResolver;

impl Resolve for SafeResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let addrs = tokio::net::lookup_host((host.as_str(), 0))
                .await
                .map_err(|error| Box::new(error) as Box<dyn std::error::Error + Send + Sync>)?;
            let safe: Vec<SocketAddr> = addrs.filter(|addr| url::is_public_ip(addr.ip())).collect();
            if safe.is_empty() {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "blocked private or local address",
                ))
                    as Box<dyn std::error::Error + Send + Sync>);
            }
            Ok(Box::new(safe.into_iter()) as Addrs)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn rejects_private_targets_before_connecting() {
        assert!(url::validate_fetch_url("http://127.0.0.1/").is_err());
        assert!(url::validate_fetch_url("http://[::1]/").is_err());
        assert!(url::validate_fetch_url("https://example.com/").is_ok());
    }

    #[tokio::test]
    async fn fetches_and_extracts_a_page() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = [0u8; 2_048];
            let _ = socket.read(&mut buffer).await;
            let body = "<html><head><title>Test page</title></head><body>\
                <article><p>Hello from the test page.</p></article></body></html>";
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
        });
        let client = reqwest::Client::builder()
            .resolve("phi.test", addr)
            .no_proxy()
            .build()
            .unwrap();
        let response = fetch(
            &client,
            "http://phi.test/page",
            1_000_000,
            Duration::from_secs(5),
            10_000,
            0,
            CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!(response.title, "Test page");
        assert!(response.content.contains("Hello from the test page."));
        assert!(!response.truncated);
    }
}
