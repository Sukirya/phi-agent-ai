use phi_domain::contracts::web::{
    WebConfigInput, WebFetchConfigInput, WebFetchRequest, WebSearchConfigInput, WebSearchRequest,
};
use phi_i18n as i18n;

use crate::cli::GlobalOptions;
use crate::cli::web::WebConfigPatch;

use super::support::{open_node, print_json};

pub(super) fn status(global: &GlobalOptions) -> Result<i32, String> {
    let node = open_node(global, false)?;
    print_json(&node.web_status())?;
    Ok(0)
}

pub(super) fn configure(global: &GlobalOptions, patch: WebConfigPatch) -> Result<i32, String> {
    let node = open_node(global, true)?;
    let status = node
        .web_status()
        .ok_or_else(|| i18n::t("Web access is not available"))?;
    let input = WebConfigInput {
        search: WebSearchConfigInput {
            enabled: patch.search_enabled.unwrap_or(status.search.enabled),
            provider: patch.search_provider.unwrap_or(status.search.provider),
            endpoint: patch.search_endpoint.unwrap_or(status.search.endpoint),
            api_key: patch.search_api_key,
            clear_api_key: patch.clear_search_api_key,
            max_results: patch
                .search_max_results
                .unwrap_or(status.search.max_results),
            max_per_turn: patch
                .search_max_per_turn
                .unwrap_or(status.search.max_per_turn),
            egress_granted: patch.search_egress.unwrap_or(status.search.egress_granted),
        },
        fetch: WebFetchConfigInput {
            enabled: patch.fetch_enabled.unwrap_or(status.fetch.enabled),
            egress_granted: patch.fetch_egress.unwrap_or(status.fetch.egress_granted),
            max_bytes: patch.fetch_max_bytes.unwrap_or(status.fetch.max_bytes),
            timeout_secs: patch
                .fetch_timeout_secs
                .unwrap_or(status.fetch.timeout_secs),
            max_chars: patch.fetch_max_chars.unwrap_or(status.fetch.max_chars),
            max_per_turn: patch
                .fetch_max_per_turn
                .unwrap_or(status.fetch.max_per_turn),
        },
    };
    print_json(&node.configure_web(input)?)?;
    Ok(0)
}

pub(super) async fn search(
    global: &GlobalOptions,
    query: String,
    max_results: Option<u32>,
) -> Result<i32, String> {
    let node = open_node(global, false)?;
    let response = node
        .web_search(WebSearchRequest { query, max_results })
        .await?;
    print_json(&response)?;
    Ok(0)
}

pub(super) async fn fetch(
    global: &GlobalOptions,
    url: String,
    start_index: Option<usize>,
    max_chars: Option<usize>,
) -> Result<i32, String> {
    let node = open_node(global, false)?;
    let response = node
        .web_fetch(WebFetchRequest {
            url,
            start_index,
            max_chars,
        })
        .await?;
    print_json(&response)?;
    Ok(0)
}
