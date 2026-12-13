use tokio_util::sync::CancellationToken;

use phi_domain::contracts::web::{
    WebConfigInput, WebFetchRequest, WebFetchResponse, WebSearchRequest, WebSearchResponse,
    WebStatus,
};
use phi_i18n as i18n;

use crate::node::Node;

impl Node {
    pub fn web_status(&self) -> Option<WebStatus> {
        self.web.as_ref().map(|web| web.status())
    }

    pub fn configure_web(&self, input: WebConfigInput) -> Result<WebStatus, String> {
        self.require_writable()?;
        self.web
            .as_ref()
            .ok_or_else(|| i18n::t("Web access is not available"))?
            .configure(input)
    }

    pub async fn web_search(&self, request: WebSearchRequest) -> Result<WebSearchResponse, String> {
        self.web
            .as_ref()
            .ok_or_else(|| i18n::t("Web search is not available"))?
            .search_request(request, CancellationToken::new())
            .await
    }

    pub async fn web_fetch(&self, request: WebFetchRequest) -> Result<WebFetchResponse, String> {
        self.web
            .as_ref()
            .ok_or_else(|| i18n::t("Web fetch is not available"))?
            .fetch_request(request, CancellationToken::new())
            .await
    }
}
