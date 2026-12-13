//! Connector connections: authorization, credential storage and scoping.
//!
//! Installing a plugin and connecting an account are separate user actions.
//! A connector is a named group of tools that needs a connection before those
//! tools appear in the model catalog. Connections are per instance: one
//! connector can hold several accounts, and the newest connected instance is
//! the default.
//!
//! Credential storage: this module keeps secrets in
//! `<data-dir>/secrets/connectors.json`, written atomically with `0600` on
//! Unix. The file never leaves the machine and is never included in logs or
//! views. Replacing this store with an OS keychain implementation is a
//! contained change behind this module; the rest of the connector code does
//! not touch secret bytes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use phi_contracts::plugin::{
    ConnectionView, ConnectorCompleteInput, ConnectorConnectView, ConnectorField,
    ConnectorManifest, ConnectorView, OAuthSpec,
};
use phi_i18n as i18n;
use phi_kernel::fs_atomic::write_atomic;
use phi_kernel::ports::LogPort;

const ATTEMPT_TTL: Duration = Duration::from_secs(15 * 60);

/// Sidecar calls needed for connector flows implemented by the plugin.
#[async_trait]
pub trait ConnectorRuntime: Send + Sync {
    async fn call(
        &self,
        plugin_id: &str,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String>;
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConnectionRecord {
    id: String,
    plugin_id: String,
    connector_id: String,
    label: String,
    account: String,
    /// `connected`, `expired` or `error`.
    status: String,
    connected_at: String,
    expires_at: Option<String>,
    error: Option<String>,
    secret_ref: Option<String>,
    #[serde(default)]
    meta: BTreeMap<String, String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConnectorState {
    #[serde(default)]
    connections: Vec<ConnectionRecord>,
}

#[derive(Default, Serialize, Deserialize)]
struct Secrets {
    #[serde(default)]
    entries: BTreeMap<String, Value>,
}

enum Pending {
    OAuth {
        verifier: String,
        redirect_uri: String,
        spec: OAuthSpec,
    },
    Custom,
}

pub enum ConnectStatus {
    Pending,
    Connected,
    Failed(String),
}

pub struct ConnectorStore {
    path: PathBuf,
    secrets_path: PathBuf,
    state: std::sync::Mutex<ConnectorState>,
    secrets: std::sync::Mutex<Secrets>,
    pending: std::sync::Mutex<BTreeMap<String, Pending>>,
    finished: std::sync::Mutex<BTreeMap<String, ConnectStatus>>,
    runtime: std::sync::RwLock<Option<Arc<dyn ConnectorRuntime>>>,
    log: Arc<dyn LogPort>,
}

impl ConnectorStore {
    pub fn load(data_dir: &Path, log: Arc<dyn LogPort>) -> Result<Arc<Self>, String> {
        let path = data_dir.join("connectors.json");
        let secrets_path = data_dir.join("secrets").join("connectors.json");
        let state = read_json::<ConnectorState>(&path).unwrap_or_default();
        let secrets = read_json::<Secrets>(&secrets_path).unwrap_or_default();
        Ok(Arc::new(Self {
            path,
            secrets_path,
            state: std::sync::Mutex::new(state),
            secrets: std::sync::Mutex::new(secrets),
            pending: std::sync::Mutex::new(BTreeMap::new()),
            finished: std::sync::Mutex::new(BTreeMap::new()),
            runtime: std::sync::RwLock::new(None),
            log,
        }))
    }

    pub fn set_runtime(&self, runtime: Arc<dyn ConnectorRuntime>) {
        *self.runtime.write().unwrap() = Some(runtime);
    }

    fn save(&self) -> Result<(), String> {
        let state = self.state.lock().unwrap();
        let bytes = serde_json::to_vec_pretty(&*state)
            .map_err(|error| format!("Failed to encode connectors: {error}"))?;
        write_atomic(&self.path, &bytes)
    }

    fn save_secrets(&self) -> Result<(), String> {
        let secrets = self.secrets.lock().unwrap();
        let bytes = serde_json::to_vec(&*secrets)
            .map_err(|error| format!("Failed to encode connector secrets: {error}"))?;
        write_atomic(&self.secrets_path, &bytes)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(metadata) = std::fs::metadata(&self.secrets_path) {
                let mut permissions = metadata.permissions();
                permissions.set_mode(0o600);
                let _ = std::fs::set_permissions(&self.secrets_path, permissions);
            }
        }
        Ok(())
    }

    /// Views for every connector declared by an enabled plugin.
    pub fn views(&self, connectors: &[(String, String, ConnectorManifest)]) -> Vec<ConnectorView> {
        let state = self.state.lock().unwrap();
        let secrets = self.secrets.lock().unwrap();
        let mut out: Vec<ConnectorView> = connectors
            .iter()
            .map(|(plugin_id, plugin_name, manifest)| {
                let mut connections: Vec<ConnectionView> = state
                    .connections
                    .iter()
                    .filter(|record| {
                        record.plugin_id == *plugin_id && record.connector_id == manifest.id
                    })
                    .map(|record| ConnectionView {
                        id: record.id.clone(),
                        account: record.account.clone(),
                        label: record.label.clone(),
                        status: connection_status(record, &secrets),
                        connected_at: record.connected_at.clone(),
                        expires_at: record.expires_at.clone(),
                        error: record.error.clone(),
                    })
                    .collect();
                connections.sort_by(|a, b| a.connected_at.cmp(&b.connected_at));
                ConnectorView {
                    id: manifest.id.clone(),
                    plugin_id: plugin_id.clone(),
                    plugin_name: plugin_name.clone(),
                    name: manifest.name.clone(),
                    description: manifest.description.clone(),
                    icon: manifest.icon.clone(),
                    auth_kind: manifest.auth.kind.clone(),
                    scopes: manifest.scopes.clone(),
                    fields: manifest.auth.fields.clone(),
                    instructions: manifest.auth.instructions.clone(),
                    connections,
                    tools: manifest.tools.clone(),
                }
            })
            .collect();
        out.sort_by(|a, b| a.plugin_name.cmp(&b.plugin_name).then(a.name.cmp(&b.name)));
        out
    }

    pub fn is_connected(&self, plugin_id: &str, connector_id: &str) -> bool {
        let state = self.state.lock().unwrap();
        let secrets = self.secrets.lock().unwrap();
        state.connections.iter().any(|record| {
            record.plugin_id == plugin_id
                && record.connector_id == connector_id
                && connection_status(record, &secrets) == "connected"
        })
    }

    /// Begin an authorization flow. OAuth flows start a loopback listener and
    /// return the URL to show the user; API-key flows return the field list.
    pub async fn begin(
        self: &Arc<Self>,
        plugin_id: &str,
        connector: &ConnectorManifest,
        label: Option<&str>,
    ) -> Result<ConnectorConnectView, String> {
        let attempt_id = uuid::Uuid::new_v4().simple().to_string();
        match connector.auth.kind.as_str() {
            "api_key" => {
                self.finished
                    .lock()
                    .unwrap()
                    .insert(attempt_id.clone(), ConnectStatus::Pending);
                Ok(ConnectorConnectView {
                    url: None,
                    instructions: connector.auth.instructions.clone(),
                    fields: connector.auth.fields.clone(),
                    attempt_id,
                })
            }
            "oauth2" => {
                let spec =
                    connector.auth.oauth.clone().ok_or_else(|| {
                        "Connector is missing its OAuth configuration".to_string()
                    })?;
                let verifier = format!(
                    "{}{}",
                    uuid::Uuid::new_v4().simple(),
                    uuid::Uuid::new_v4().simple()
                );
                let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
                let state = uuid::Uuid::new_v4().simple().to_string();
                let listener =
                    tokio::net::TcpListener::bind("127.0.0.1:0")
                        .await
                        .map_err(|error| {
                            format!("Failed to start the OAuth callback listener: {error}")
                        })?;
                let port = listener
                    .local_addr()
                    .map_err(|error| format!("Failed to read the callback address: {error}"))?
                    .port();
                let redirect_uri = format!("http://127.0.0.1:{port}/callback");

                let mut url = reqwest::Url::parse(&spec.authorization_url)
                    .map_err(|error| format!("Invalid authorization URL: {error}"))?;
                {
                    let mut query = url.query_pairs_mut();
                    query.append_pair("response_type", "code");
                    query.append_pair("client_id", &spec.client_id);
                    query.append_pair("redirect_uri", &redirect_uri);
                    query.append_pair("state", &state);
                    if !spec.scopes.is_empty() {
                        query.append_pair("scope", &spec.scopes.join(" "));
                    }
                    if spec.pkce {
                        query.append_pair("code_challenge", &challenge);
                        query.append_pair("code_challenge_method", "S256");
                    }
                    for (key, value) in &spec.extra_authorize_params {
                        query.append_pair(key, value);
                    }
                }

                let pending = Pending::OAuth {
                    verifier: verifier.clone(),
                    redirect_uri: redirect_uri.clone(),
                    spec: spec.clone(),
                };
                self.pending
                    .lock()
                    .unwrap()
                    .insert(attempt_id.clone(), pending);
                self.finished
                    .lock()
                    .unwrap()
                    .insert(attempt_id.clone(), ConnectStatus::Pending);

                let store = self.clone();
                let attempt = attempt_id.clone();
                let label = label.map(str::to_string);
                let connector = connector.clone();
                let plugin_id = plugin_id.to_string();
                let instructions = if connector.auth.instructions.is_empty() {
                    i18n::t(
                        "Open the authorization page, approve access, then return here. The page redirects to this machine automatically.",
                    )
                } else {
                    connector.auth.instructions.clone()
                };
                tokio::spawn(async move {
                    let outcome = wait_for_oauth_callback(listener, &state, ATTEMPT_TTL).await;
                    match outcome {
                        Ok(code) => {
                            match store
                                .exchange_oauth(&connector, &spec, &code, &verifier, &redirect_uri)
                                .await
                            {
                                Ok(mut secret) => {
                                    if let Ok(spec_value) = serde_json::to_value(&spec) {
                                        secret["oauth_spec"] = spec_value;
                                    }
                                    if let Err(error) = store.add_record(
                                        &plugin_id,
                                        &connector,
                                        label.as_deref(),
                                        secret,
                                    ) {
                                        store.finish(&attempt, ConnectStatus::Failed(error));
                                        return;
                                    }
                                    store.finish(&attempt, ConnectStatus::Connected);
                                }
                                Err(error) => store.finish(&attempt, ConnectStatus::Failed(error)),
                            }
                        }
                        Err(error) => store.finish(&attempt, ConnectStatus::Failed(error)),
                    }
                });

                Ok(ConnectorConnectView {
                    url: Some(url.to_string()),
                    instructions,
                    fields: Vec::new(),
                    attempt_id,
                })
            }
            "custom" => {
                self.pending
                    .lock()
                    .unwrap()
                    .insert(attempt_id.clone(), Pending::Custom);
                self.finished
                    .lock()
                    .unwrap()
                    .insert(attempt_id.clone(), ConnectStatus::Pending);
                let runtime = {
                    let guard = self.runtime.read().unwrap();
                    guard.clone()
                }
                .ok_or_else(|| "This connector needs a running plugin runtime".to_string())?;
                let response = runtime
                    .call(
                        plugin_id,
                        "connection.begin",
                        json!({ "connector": connector.id, "label": label }),
                        Duration::from_secs(30),
                    )
                    .await?;
                Ok(ConnectorConnectView {
                    url: response
                        .get("url")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    instructions: response
                        .get("instructions")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or_else(|| connector.auth.instructions.clone()),
                    fields: parse_fields(response.get("fields")),
                    attempt_id,
                })
            }
            other => Err(format!("Unknown connector auth kind `{other}`")),
        }
    }

    pub fn status(&self, attempt_id: &str) -> Option<ConnectStatus> {
        self.finished
            .lock()
            .unwrap()
            .get(attempt_id)
            .map(|status| match status {
                ConnectStatus::Pending => ConnectStatus::Pending,
                ConnectStatus::Connected => ConnectStatus::Connected,
                ConnectStatus::Failed(error) => ConnectStatus::Failed(error.clone()),
            })
    }

    fn finish(&self, attempt_id: &str, status: ConnectStatus) {
        self.finished
            .lock()
            .unwrap()
            .insert(attempt_id.to_string(), status);
        self.pending.lock().unwrap().remove(attempt_id);
    }

    /// Complete an API-key or pasted-code flow.
    pub async fn complete(
        self: &Arc<Self>,
        plugin_id: &str,
        connector: &ConnectorManifest,
        input: &ConnectorCompleteInput,
    ) -> Result<(), String> {
        match connector.auth.kind.as_str() {
            "api_key" => {
                let mut secret = serde_json::Map::new();
                secret.insert("kind".to_string(), Value::String("api_key".to_string()));
                for field in &connector.auth.fields {
                    let value = input
                        .fields
                        .get(&field.key)
                        .map(|value| value.trim())
                        .unwrap_or_default();
                    if value.is_empty() {
                        return Err(format!("{} is required", field.label));
                    }
                    secret.insert(field.key.clone(), Value::String(value.to_string()));
                }
                self.add_record(
                    plugin_id,
                    connector,
                    input.label.as_deref(),
                    Value::Object(secret.clone()),
                )?;
                if !input.attempt_id.is_empty() {
                    self.finish(&input.attempt_id, ConnectStatus::Connected);
                }
                Ok(())
            }
            "oauth2" => {
                let pending = self
                    .pending
                    .lock()
                    .unwrap()
                    .remove(&input.attempt_id)
                    .ok_or_else(|| "This authorization attempt has expired".to_string())?;
                let Pending::OAuth {
                    verifier,
                    redirect_uri,
                    spec,
                } = pending
                else {
                    return Err("Attempt does not match an OAuth flow".to_string());
                };
                let code = input
                    .code
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| "Paste the authorization code or redirect URL".to_string())?;
                let code = extract_code(code);
                let mut secret = self
                    .exchange_oauth(connector, &spec, &code, &verifier, &redirect_uri)
                    .await?;
                if let Ok(spec_value) = serde_json::to_value(&spec) {
                    secret["oauth_spec"] = spec_value;
                }
                self.add_record(plugin_id, connector, input.label.as_deref(), secret)?;
                self.finish(&input.attempt_id, ConnectStatus::Connected);
                Ok(())
            }
            "custom" => {
                let pending = self.pending.lock().unwrap().remove(&input.attempt_id);
                if pending.is_none() {
                    return Err("This authorization attempt has expired".to_string());
                }
                let runtime = {
                    let guard = self.runtime.read().unwrap();
                    guard.clone()
                }
                .ok_or_else(|| "This connector needs a running plugin runtime".to_string())?;
                let response = runtime
                    .call(
                        plugin_id,
                        "connection.complete",
                        json!({
                            "connector": connector.id,
                            "fields": input.fields,
                        }),
                        Duration::from_secs(60),
                    )
                    .await?;
                let account = response
                    .get("account")
                    .and_then(Value::as_str)
                    .unwrap_or("Connected")
                    .to_string();
                self.add_record_with_account(
                    plugin_id,
                    connector,
                    input.label.as_deref(),
                    account,
                    None,
                    json!({}),
                )?;
                self.finish(&input.attempt_id, ConnectStatus::Connected);
                Ok(())
            }
            other => Err(format!("Unknown connector auth kind `{other}`")),
        }
    }

    fn add_record(
        &self,
        plugin_id: &str,
        connector: &ConnectorManifest,
        label: Option<&str>,
        secret: Value,
    ) -> Result<(), String> {
        let account = secret
            .get("account")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| {
                connector
                    .auth
                    .fields
                    .iter()
                    .find(|field| field.secret)
                    .and_then(|field| secret.get(&field.key))
                    .and_then(Value::as_str)
                    .map(mask_account)
            })
            .unwrap_or_else(|| i18n::t("Connected account"));
        let expires_at = secret
            .get("expires_at")
            .and_then(Value::as_str)
            .map(str::to_string);
        self.add_record_with_account(plugin_id, connector, label, account, expires_at, secret)
    }

    fn add_record_with_account(
        &self,
        plugin_id: &str,
        connector: &ConnectorManifest,
        label: Option<&str>,
        account: String,
        expires_at: Option<String>,
        secret: Value,
    ) -> Result<(), String> {
        let id = format!("con_{}", uuid::Uuid::new_v4().simple());
        let secret_ref = if secret.as_object().is_some_and(|object| !object.is_empty()) {
            {
                let mut secrets = self.secrets.lock().unwrap();
                secrets.entries.insert(id.clone(), secret);
            }
            self.save_secrets()?;
            Some(id.clone())
        } else {
            None
        };
        let record = ConnectionRecord {
            id: id.clone(),
            plugin_id: plugin_id.to_string(),
            connector_id: connector.id.clone(),
            label: label
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| account.clone()),
            account,
            status: "connected".to_string(),
            connected_at: now_rfc3339(),
            expires_at,
            error: None,
            secret_ref,
            meta: BTreeMap::new(),
        };
        self.state.lock().unwrap().connections.push(record);
        self.save()
    }

    /// Remove a connection and its secret.
    pub async fn disconnect(&self, plugin_id: &str, connection_id: &str) -> Result<bool, String> {
        let removed = {
            let mut state = self.state.lock().unwrap();
            let before = state.connections.len();
            let removed = state
                .connections
                .iter()
                .find(|record| record.id == connection_id && record.plugin_id == plugin_id)
                .cloned();
            state
                .connections
                .retain(|record| !(record.id == connection_id && record.plugin_id == plugin_id));
            if state.connections.len() == before {
                None
            } else {
                removed
            }
        };
        let Some(record) = removed else {
            return Ok(false);
        };
        if let Some(secret_ref) = record.secret_ref {
            let removed = {
                let mut secrets = self.secrets.lock().unwrap();
                secrets.entries.remove(&secret_ref).is_some()
            };
            if removed {
                self.save_secrets()?;
            }
        }
        self.save()?;
        let runtime = {
            let guard = self.runtime.read().unwrap();
            guard.clone()
        };
        if let Ok(runtime) = runtime.ok_or(()) {
            let _ = runtime
                .call(
                    plugin_id,
                    "connection.revoke",
                    json!({ "connector": record.connector_id, "connectionId": connection_id }),
                    Duration::from_secs(30),
                )
                .await;
        }
        Ok(true)
    }

    pub async fn test(
        &self,
        plugin_id: &str,
        connector: &ConnectorManifest,
        connection_id: &str,
    ) -> Result<Option<String>, String> {
        let credentials = self
            .credentials(plugin_id, &connector.id)
            .await?
            .ok_or_else(|| i18n::t("Connect this connector first"))?;
        let runtime = {
            let guard = self.runtime.read().unwrap();
            guard.clone()
        };
        if let Some(runtime) = runtime {
            let response = match runtime
                .call(
                    plugin_id,
                    "connection.test",
                    json!({ "connector": connector.id, "connectionId": connection_id, "connection": credentials }),
                    Duration::from_secs(30),
                )
                .await
            {
                Ok(response) => response,
                // A declarative connector (API key only) has no sidecar to
                // call; the stored credential is the whole test.
                Err(error) if error.contains("does not provide an executable runtime") => {
                    return Ok(None);
                }
                Err(error) => return Err(error),
            };
            let ok = response.get("ok").and_then(Value::as_bool).unwrap_or(true);
            let message = response
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_string);
            if !ok {
                return Err(message.unwrap_or_else(|| i18n::t("Connection test failed")));
            }
            return Ok(message);
        }
        Ok(None)
    }

    /// Credentials for a tool invocation. Refreshes an expired OAuth token when
    /// a refresh token is available.
    pub async fn credentials(
        &self,
        plugin_id: &str,
        connector_id: &str,
    ) -> Result<Option<Value>, String> {
        let record = {
            let state = self.state.lock().unwrap();
            let secrets = self.secrets.lock().unwrap();
            state
                .connections
                .iter()
                .filter(|record| {
                    record.plugin_id == plugin_id && record.connector_id == connector_id
                })
                .filter(|record| connection_status(record, &secrets) == "connected")
                .max_by(|a, b| a.connected_at.cmp(&b.connected_at))
                .cloned()
        };
        let Some(record) = record else {
            return Ok(None);
        };
        let mut secret = record
            .secret_ref
            .as_ref()
            .and_then(|secret_ref| {
                self.secrets
                    .lock()
                    .unwrap()
                    .entries
                    .get(secret_ref)
                    .cloned()
            })
            .unwrap_or_else(|| json!({}));
        if let Some(expires_at) = &record.expires_at {
            if expired(expires_at) {
                if let Some(refresh_token) = secret
                    .get("refresh_token")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                {
                    let spec: OAuthSpec = secret
                        .get("oauth_spec")
                        .cloned()
                        .and_then(|value| serde_json::from_value(value).ok())
                        .ok_or_else(|| {
                            "Connector OAuth configuration is unavailable".to_string()
                        })?;
                    let refreshed = refresh_oauth(&spec, &refresh_token).await?;
                    if let Some(object) = secret.as_object_mut() {
                        for (key, value) in refreshed {
                            object.insert(key, value);
                        }
                    }
                    self.store_secret(&record.id, secret.clone())?;
                }
            }
        }
        let kind = secret
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let fields = if kind == "api_key" {
            let mut fields = secret.clone();
            if let Some(object) = fields.as_object_mut() {
                object.remove("kind");
                object.remove("access_token");
                object.remove("refresh_token");
            }
            fields
        } else {
            secret.get("fields").cloned().unwrap_or(Value::Null)
        };
        Ok(Some(json!({
            "id": record.id,
            "account": record.account,
            "label": record.label,
            "kind": kind,
            "accessToken": secret.get("access_token").cloned().unwrap_or(Value::Null),
            "fields": fields,
            "meta": record.meta,
        })))
    }

    fn store_secret(&self, connection_id: &str, secret: Value) -> Result<(), String> {
        {
            let mut secrets = self.secrets.lock().unwrap();
            secrets.entries.insert(connection_id.to_string(), secret);
        }
        self.save_secrets()
    }

    async fn exchange_oauth(
        &self,
        _connector: &ConnectorManifest,
        spec: &OAuthSpec,
        code: &str,
        verifier: &str,
        redirect_uri: &str,
    ) -> Result<Value, String> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|error| format!("Failed to create the OAuth client: {error}"))?;
        let mut form: Vec<(String, String)> = vec![
            ("grant_type".to_string(), "authorization_code".to_string()),
            ("code".to_string(), code.to_string()),
            ("client_id".to_string(), spec.client_id.clone()),
            ("redirect_uri".to_string(), redirect_uri.to_string()),
        ];
        if spec.pkce {
            form.push(("code_verifier".to_string(), verifier.to_string()));
        }
        if let Some(secret) = &spec.client_secret {
            form.push(("client_secret".to_string(), secret.clone()));
        }
        for (key, value) in &spec.extra_token_params {
            form.push((key.clone(), value.clone()));
        }
        let response = client
            .post(&spec.token_url)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(form_body(&form))
            .send()
            .await
            .map_err(|error| format!("Token exchange failed: {error}"))?;
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|error| format!("Token exchange response failed: {error}"))?;
        if !status.is_success() {
            return Err(format!(
                "Token exchange was rejected ({status}): {}",
                truncate(&text, 400)
            ));
        }
        let value: Value = serde_json::from_str(&text)
            .map_err(|error| format!("Token endpoint returned invalid JSON: {error}"))?;
        let access_token = value
            .get("access_token")
            .and_then(Value::as_str)
            .ok_or_else(|| "Token endpoint did not return an access token".to_string())?;
        let mut secret = json!({
            "kind": "oauth2",
            "access_token": access_token,
            "refresh_token": value.get("refresh_token").cloned(),
            "token_type": value.get("token_type").cloned(),
        });
        if let Some(seconds) = value.get("expires_in").and_then(Value::as_u64) {
            let expires = chrono::Utc::now() + chrono::Duration::seconds(seconds as i64);
            secret["expires_at"] = Value::String(expires.to_rfc3339());
        }
        self.log.info(&format!(
            "connector oauth token acquired ({} chars)",
            access_token.len()
        ));
        Ok(secret)
    }
}

fn parse_fields(value: Option<&Value>) -> Vec<ConnectorField> {
    value
        .and_then(Value::as_array)
        .map(|fields| {
            fields
                .iter()
                .filter_map(|field| {
                    Some(ConnectorField {
                        key: field.get("key")?.as_str()?.to_string(),
                        label: field
                            .get("label")
                            .and_then(Value::as_str)
                            .unwrap_or("Value")
                            .to_string(),
                        placeholder: field
                            .get("placeholder")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        secret: field.get("secret").and_then(Value::as_bool).unwrap_or(true),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn extract_code(value: &str) -> String {
    let value = value.trim();
    if let Ok(url) = reqwest::Url::parse(value) {
        for (key, part) in url.query_pairs() {
            if key == "code" {
                return part.into_owned();
            }
        }
    }
    value.to_string()
}

async fn refresh_oauth(
    spec: &OAuthSpec,
    refresh_token: &str,
) -> Result<BTreeMap<String, Value>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| format!("Failed to create the OAuth client: {error}"))?;
    let mut form: Vec<(String, String)> = vec![
        ("grant_type".to_string(), "refresh_token".to_string()),
        ("refresh_token".to_string(), refresh_token.to_string()),
        ("client_id".to_string(), spec.client_id.clone()),
    ];
    if let Some(secret) = &spec.client_secret {
        form.push(("client_secret".to_string(), secret.clone()));
    }
    for (key, value) in &spec.extra_token_params {
        form.push((key.clone(), value.clone()));
    }
    let response = client
        .post(&spec.token_url)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(form_body(&form))
        .send()
        .await
        .map_err(|error| format!("Token refresh failed: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "Token refresh was rejected ({})",
            response.status()
        ));
    }
    let value: Value = response
        .json()
        .await
        .map_err(|error| format!("Token refresh returned invalid JSON: {error}"))?;
    let mut out = BTreeMap::new();
    if let Some(access) = value.get("access_token").and_then(Value::as_str) {
        out.insert(
            "access_token".to_string(),
            Value::String(access.to_string()),
        );
    }
    if let Some(refresh) = value.get("refresh_token") {
        out.insert("refresh_token".to_string(), refresh.clone());
    }
    if let Some(seconds) = value.get("expires_in").and_then(Value::as_u64) {
        let expires = chrono::Utc::now() + chrono::Duration::seconds(seconds as i64);
        out.insert(
            "expires_at".to_string(),
            Value::String(expires.to_rfc3339()),
        );
    }
    Ok(out)
}

async fn wait_for_oauth_callback(
    listener: tokio::net::TcpListener,
    expected_state: &str,
    ttl: Duration,
) -> Result<String, String> {
    use tokio::io::AsyncReadExt;
    let deadline = tokio::time::Instant::now() + ttl;
    loop {
        let accept = tokio::time::timeout_at(deadline, listener.accept()).await;
        let Ok(Ok((mut socket, _))) = accept else {
            return Err("Authorization timed out".to_string());
        };
        let mut buffer = vec![0u8; 8 * 1024];
        let read = tokio::time::timeout(Duration::from_secs(10), socket.read(&mut buffer)).await;
        let Ok(Ok(read)) = read else {
            continue;
        };
        let request = String::from_utf8_lossy(&buffer[..read]);
        let path = request
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .unwrap_or("/");
        let Some(query) = path.split_once('?').map(|(_, query)| query) else {
            let _ = write_browser_response(&mut socket, "Invalid callback").await;
            continue;
        };
        let mut code = None;
        let mut state = None;
        let mut error = None;
        for pair in query.split('&') {
            let Some((key, value)) = pair.split_once('=') else {
                continue;
            };
            let value = percent_decode(value);
            match key {
                "code" => code = Some(value),
                "state" => state = Some(value),
                "error" => error = Some(value),
                _ => {}
            }
        }
        if let Some(error) = error {
            let _ = write_browser_response(&mut socket, "Authorization was cancelled").await;
            return Err(format!("Authorization was rejected: {error}"));
        }
        match (code, state) {
            (Some(code), Some(state)) if state == expected_state => {
                let _ = write_browser_response(
                    &mut socket,
                    "Authorization complete. You can return to Phi Agent.",
                )
                .await;
                return Ok(code);
            }
            (Some(_), _) => {
                let _ = write_browser_response(&mut socket, "State check failed").await;
                return Err("Authorization state did not match".to_string());
            }
            _ => {
                let _ = write_browser_response(&mut socket, "Missing authorization code").await;
            }
        }
    }
}

async fn write_browser_response(
    socket: &mut tokio::net::TcpStream,
    message: &str,
) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;
    let body = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>Phi Agent</title><body style=\"font-family:system-ui;padding:40px\"><p>{message}</p></body>"
    );
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    socket.write_all(response.as_bytes()).await?;
    socket.shutdown().await
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte);
                    index += 3;
                    continue;
                }
                out.push(bytes[index]);
                index += 1;
            }
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn connection_status(record: &ConnectionRecord, secrets: &Secrets) -> String {
    if record.status != "connected" {
        return record.status.clone();
    }
    let Some(expires_at) = &record.expires_at else {
        return "connected".to_string();
    };
    if !expired(expires_at) {
        return "connected".to_string();
    }
    // An expired access token is fine when a refresh token can replace it.
    let refreshable = record
        .secret_ref
        .as_ref()
        .and_then(|secret_ref| secrets.entries.get(secret_ref))
        .and_then(|secret| secret.get("refresh_token"))
        .is_some();
    if refreshable {
        "connected".to_string()
    } else {
        "expired".to_string()
    }
}

fn expired(expires_at: &str) -> bool {
    chrono::DateTime::parse_from_rfc3339(expires_at)
        .map(|time| time.with_timezone(&chrono::Utc) <= chrono::Utc::now())
        .unwrap_or(false)
}

fn mask_account(value: &str) -> String {
    let value = value.trim();
    let count = value.chars().count();
    if count <= 4 {
        return "••••".to_string();
    }
    let tail: String = value.chars().skip(count - 4).collect();
    format!("••••{tail}")
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn read_json<T: serde::de::DeserializeOwned + Default>(path: &Path) -> Option<T> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn truncate(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

/// `application/x-www-form-urlencoded` body. Kept local so the plugin runtime
/// does not depend on a form feature of the HTTP client.
fn form_body(pairs: &[(String, String)]) -> String {
    let mut out = String::new();
    for (index, (key, value)) in pairs.iter().enumerate() {
        if index > 0 {
            out.push('&');
        }
        out.push_str(&percent_encode(key));
        out.push('=');
        out.push_str(&percent_encode(value));
    }
    out
}

fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            b' ' => out.push('+'),
            byte => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}
