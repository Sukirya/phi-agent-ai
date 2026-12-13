use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::server::TlsStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
use tokio_tungstenite::tungstenite::http::Response as HttpResponse;
use tokio_tungstenite::{WebSocketStream, accept_hdr_async};
use tokio_util::sync::CancellationToken;

use phi_adapters::system::StderrLog;
use phi_i18n as i18n;
use phi_kernel::ports::LogPort;
use phi_node::{Node, SendOptions};

use crate::hub::AttachHub;
use crate::identity::{Identity, KEY_LEN, decode_fixed, encode, random_bytes, secret_hash};
use crate::protocol::{
    ClientFrame, Command, CommandOutcome, PROTOCOL_VERSION, PairingProof, PeerRole, ServerFrame,
    error_code, hello_signing_message, welcome_signing_message,
};
use crate::store::{
    CommandStore, DeviceRecord, DeviceStore, InviteAck, InviteRequest, PairingSession,
    PairingStore, ServerInfo, StoredCommand, attach_dir, invites_dir, now_rfc3339, parse_time,
    read_server_info, server_info_path, write_server_info,
};
use crate::tls::{ServerTls, load_or_create_server_tls, tls_dir};
use crate::token::{PairingLink, new_pairing_secret};

pub const ATTACH_PATH: &str = "/v1/attach";

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_PAIRING_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const INVITE_POLL_INTERVAL: Duration = Duration::from_millis(250);
const INVITE_MAX_AGE: Duration = Duration::from_secs(60 * 60);

type TlsWebSocket = WebSocketStream<TlsStream<TcpStream>>;
type Reader = SplitStream<TlsWebSocket>;
type Writer = SplitSink<TlsWebSocket, Message>;

pub(crate) type Outbound = mpsc::UnboundedSender<Message>;

pub(crate) fn outbound_channel() -> (Outbound, mpsc::UnboundedReceiver<Message>) {
    mpsc::unbounded_channel()
}

pub(crate) fn send_frame(out: &Outbound, frame: &ServerFrame) {
    if let Ok(text) = serde_json::to_string(frame) {
        let _ = out.send(Message::text(text));
    }
}

#[derive(Clone, Debug)]
pub struct AttachServerConfig {
    pub listen: SocketAddr,
    pub advertise_addresses: Vec<String>,
    pub pairing_ttl: Duration,
}

impl Default for AttachServerConfig {
    fn default() -> Self {
        Self {
            listen: SocketAddr::from(([127, 0, 0, 1], 7777)),
            advertise_addresses: Vec::new(),
            pairing_ttl: Duration::from_secs(10 * 60),
        }
    }
}

struct ServerState {
    node: Arc<Node>,
    hub: Arc<AttachHub>,
    identity: Identity,
    tls: ServerTls,
    devices: DeviceStore,
    pairings: PairingStore,
    commands: CommandStore,
    node_id: String,
    urls: Vec<String>,
    pairing_ttl: Duration,
    active: Mutex<HashMap<String, Vec<Outbound>>>,
    log: Arc<StderrLog>,
}

pub struct AttachServer {
    state: Arc<ServerState>,
    local_addr: SocketAddr,
    urls: Vec<String>,
    lan_reachable: bool,
    shutdown: CancellationToken,
    accept_task: tokio::task::JoinHandle<()>,
    invite_task: tokio::task::JoinHandle<()>,
}

impl AttachServer {
    pub async fn start(
        node: Arc<Node>,
        hub: Arc<AttachHub>,
        config: AttachServerConfig,
    ) -> Result<Self, String> {
        let data_dir = node.data_dir().to_path_buf();
        let dir = attach_dir(&data_dir);
        std::fs::create_dir_all(&dir).map_err(|error| {
            i18n::t_args(
                "Failed to create the attach directory: {error}",
                &[("error", error.to_string())],
            )
        })?;

        let identity = Identity::load_or_create(&dir.join("node-key.json"))?;
        let tls = load_or_create_server_tls(&tls_dir(&dir))?;
        let devices = DeviceStore::load(dir.join("devices.json"))?;
        let pairings = PairingStore::load(dir.join("pairings.json"))?;
        let commands = CommandStore::load(dir.join("command-log.json"))?;

        let listener = TcpListener::bind(config.listen).await.map_err(|error| {
            i18n::t_args(
                "Failed to listen on {addr}: {error}",
                &[
                    ("addr", config.listen.to_string()),
                    ("error", error.to_string()),
                ],
            )
        })?;
        let local_addr = listener.local_addr().map_err(|error| error.to_string())?;
        let (urls, lan_reachable) = candidate_urls(local_addr, &config.advertise_addresses)?;

        hub.bind_bus(node.bus().clone());

        let state = Arc::new(ServerState {
            node_id: node.node_id().to_string(),
            node,
            hub,
            identity,
            tls,
            devices,
            pairings,
            commands,
            urls: urls.clone(),
            pairing_ttl: config.pairing_ttl,
            active: Mutex::new(HashMap::new()),
            log: Arc::new(StderrLog),
        });

        let info = ServerInfo::new(
            state.node_id.clone(),
            state.identity.public_key_b64(),
            state.tls.fingerprint.clone(),
            state.identity.fingerprint(),
            urls.clone(),
            lan_reachable,
        );
        write_server_info(&server_info_path(&dir), &info)?;
        clean_stale_invites(&data_dir);

        let shutdown = CancellationToken::new();
        let accept_task = tokio::spawn(accept_loop(state.clone(), listener, shutdown.clone()));
        let invite_task = tokio::spawn(invite_loop(
            state.clone(),
            invites_dir(&data_dir),
            shutdown.clone(),
        ));

        state.log.info(&format!(
            "attach: listening on {local_addr} (TLS fingerprint {})",
            state.tls.fingerprint
        ));

        Ok(Self {
            state,
            local_addr,
            urls,
            lan_reachable,
            shutdown,
            accept_task,
            invite_task,
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn urls(&self) -> &[String] {
        &self.urls
    }

    pub fn lan_reachable(&self) -> bool {
        self.lan_reachable
    }

    pub fn node_id(&self) -> &str {
        &self.state.node_id
    }

    pub fn fingerprint(&self) -> String {
        self.state.identity.fingerprint()
    }

    pub fn tls_fingerprint(&self) -> &str {
        &self.state.tls.fingerprint
    }

    pub fn create_invite(
        &self,
        label: Option<&str>,
        role: PeerRole,
        ttl: Option<Duration>,
    ) -> Result<String, String> {
        let ttl = ttl.unwrap_or(self.state.pairing_ttl).min(MAX_PAIRING_TTL);
        let secret = new_pairing_secret()?;
        let pairing_id = format!("pair_{}", uuid::Uuid::new_v4().simple());
        let expires_at = chrono::Utc::now()
            + chrono::Duration::from_std(ttl).unwrap_or_else(|_| chrono::Duration::minutes(10));
        self.state.pairings.create(PairingSession {
            id: pairing_id.clone(),
            secret_hash: secret_hash(&secret),
            label: label
                .map(str::trim)
                .filter(|label| !label.is_empty())
                .map(str::to_string),
            role,
            fingerprint: self.state.identity.fingerprint(),
            created_at: now_rfc3339(),
            expires_at: expires_at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            used_at: None,
            cancelled_at: None,
            device_id: None,
        })?;
        let link = PairingLink {
            version: 1,
            pairing_id,
            secret,
            urls: self.state.urls.clone(),
            server_public_key: self.state.identity.public_key_b64(),
            tls_fingerprint: self.state.tls.fingerprint.clone(),
            node_id: self.state.node_id.clone(),
            fingerprint: self.state.identity.fingerprint(),
        };
        Ok(link.encode())
    }

    pub async fn shutdown(self) {
        self.shutdown.cancel();
        let _ = self.accept_task.await;
        let _ = self.invite_task.await;
    }
}

impl ServerState {
    fn create_invite_from_request(&self, request: &InviteRequest) -> Result<(), String> {
        self.pairings.create(PairingSession {
            id: request.pairing_id.clone(),
            secret_hash: request.secret_hash.clone(),
            label: request
                .label
                .clone()
                .map(|label| label.trim().to_string())
                .filter(|label| !label.is_empty()),
            role: request.role,
            fingerprint: self.identity.fingerprint(),
            created_at: now_rfc3339(),
            expires_at: request.expires_at.clone(),
            used_at: None,
            cancelled_at: None,
            device_id: None,
        })
    }
}

async fn accept_loop(state: Arc<ServerState>, listener: TcpListener, shutdown: CancellationToken) {
    loop {
        tokio::select! {
            _ = shutdown.cancelled() => break,
            accepted = listener.accept() => {
                match accepted {
                    Ok((stream, peer)) => {
                        let state = state.clone();
                        tokio::spawn(async move {
                            let result = tokio::time::timeout(
                                HANDSHAKE_TIMEOUT,
                                serve_connection(state, stream),
                            )
                            .await
                            .map_err(|_| i18n::t("The attach handshake timed out"))
                            .and_then(|result| result);
                            if let Err(error) = result {
                                eprintln!("[phi-attach] connection from {peer} closed: {error}");
                            }
                        });
                    }
                    Err(error) => {
                        state.log.warn(&format!("attach: accept failed: {error}"));
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                }
            }
        }
    }
}

async fn invite_loop(state: Arc<ServerState>, dir: PathBuf, shutdown: CancellationToken) {
    loop {
        tokio::select! {
            _ = shutdown.cancelled() => break,
            _ = tokio::time::sleep(INVITE_POLL_INTERVAL) => {}
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
                continue;
            }
            if path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(|stem| stem.ends_with(".ack"))
            {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            let ack_path = path.with_file_name(format!("{stem}.ack.json"));
            if ack_path.exists() {
                continue;
            }
            process_invite(&state, &path, &ack_path, stem);
        }
    }
}

fn process_invite(state: &ServerState, request_path: &Path, ack_path: &Path, stem: &str) {
    let result = (|| -> Result<String, String> {
        let raw = std::fs::read(request_path).map_err(|error| {
            i18n::t_args(
                "Failed to read the pairing request: {error}",
                &[("error", error.to_string())],
            )
        })?;
        let request: InviteRequest = serde_json::from_slice(&raw).map_err(|error| {
            i18n::t_args(
                "The pairing request is damaged: {error}",
                &[("error", error.to_string())],
            )
        })?;
        if request.version != 1 {
            return Err(i18n::t("Unsupported pairing request version"));
        }
        if hex::decode(&request.secret_hash)
            .map(|bytes| bytes.len())
            .unwrap_or(0)
            != 32
        {
            return Err(i18n::t("The pairing request has an invalid secret hash"));
        }
        let expires = parse_time(&request.expires_at)
            .ok_or_else(|| i18n::t("The pairing request has an invalid expiry"))?;
        let now = chrono::Utc::now();
        if expires <= now {
            return Err(i18n::t("The pairing request already expired"));
        }
        if expires > now + chrono::Duration::from_std(MAX_PAIRING_TTL).unwrap_or_default() {
            return Err(i18n::t(
                "The pairing request expiry is too far in the future",
            ));
        }
        state.create_invite_from_request(&request)?;
        Ok(request.pairing_id)
    })();

    let (pairing_id, ok, error) = match result {
        Ok(pairing_id) => (pairing_id, true, None),
        Err(error) => (stem.to_string(), false, Some(error)),
    };
    let ack = InviteAck {
        pairing_id,
        ok,
        error,
    };
    if let Ok(bytes) = serde_json::to_vec_pretty(&ack) {
        let _ = phi_kernel::fs_atomic::write_atomic(ack_path, &bytes);
    }
}

fn clean_stale_invites(data_dir: &Path) {
    let dir = invites_dir(data_dir);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for entry in entries.flatten() {
        let stale = entry
            .metadata()
            .ok()
            .and_then(|metadata| metadata.modified().ok())
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age > INVITE_MAX_AGE);
        if stale {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

async fn serve_connection(state: Arc<ServerState>, tcp: TcpStream) -> Result<(), String> {
    let _ = tcp.set_nodelay(true);
    let acceptor = TlsAcceptor::from(state.tls.config.clone());
    let tls_stream = acceptor.accept(tcp).await.map_err(|error| {
        i18n::t_args(
            "TLS handshake failed: {error}",
            &[("error", error.to_string())],
        )
    })?;
    let websocket = accept_hdr_async(tls_stream, |request: &Request, response: Response| {
        if request.uri().path() == ATTACH_PATH {
            Ok(response)
        } else {
            Err(HttpResponse::builder()
                .status(404)
                .body(Some("not found".to_string()))
                .expect("static response is valid"))
        }
    })
    .await
    .map_err(|error| {
        i18n::t_args(
            "WebSocket upgrade failed: {error}",
            &[("error", error.to_string())],
        )
    })?;

    let (sink, mut stream) = websocket.split();
    let (out, receiver) = outbound_channel();
    let writer = tokio::spawn(writer_loop(sink, receiver));

    let result = run_session(state, &mut stream, out.clone()).await;
    drop(out);
    let _ = writer.await;
    result
}

async fn writer_loop(mut sink: Writer, mut receiver: mpsc::UnboundedReceiver<Message>) {
    while let Some(message) = receiver.recv().await {
        if sink.send(message).await.is_err() {
            break;
        }
    }
    let _ = sink.close().await;
}

struct Authenticated {
    device_id: String,
    role: PeerRole,
    public_key: String,
}

async fn run_session(
    state: Arc<ServerState>,
    stream: &mut Reader,
    out: Outbound,
) -> Result<(), String> {
    let nonce = encode(&random_bytes::<32>()?);
    send_frame(
        &out,
        &ServerFrame::Challenge {
            protocol_version: PROTOCOL_VERSION,
            node_id: state.node_id.clone(),
            nonce: nonce.clone(),
        },
    );

    let hello = read_hello(stream).await?;
    let auth = match authenticate(&state, &nonce, hello) {
        Ok(auth) => auth,
        Err(message) => {
            send_frame(
                &out,
                &ServerFrame::Error {
                    code: error_code::UNAUTHORIZED.to_string(),
                    message: message.clone(),
                },
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
            return Err(message);
        }
    };

    send_frame(
        &out,
        &ServerFrame::Welcome {
            protocol_version: PROTOCOL_VERSION,
            node_id: state.node_id.clone(),
            server_public_key: state.identity.public_key_b64(),
            device_id: auth.device_id.clone(),
            role: auth.role,
            signature: state.identity.sign(&welcome_signing_message(
                PROTOCOL_VERSION,
                &nonce,
                &auth.public_key,
            )),
        },
    );
    state.log.info(&format!(
        "attach: device {} authenticated as {}",
        auth.device_id,
        auth.role.as_str()
    ));
    state
        .active
        .lock()
        .unwrap()
        .entry(auth.device_id.clone())
        .or_default()
        .push(out.clone());

    let mut connection = Connection {
        state: state.clone(),
        device_id: auth.device_id,
        role: auth.role,
        out: out.clone(),
        subscriptions: HashMap::new(),
        close_requested: false,
    };
    let result = connection.read_loop(stream).await;

    for subscription in connection.subscriptions.values() {
        state.hub.unsubscribe(*subscription);
    }
    if let Some(senders) = state.active.lock().unwrap().get_mut(&connection.device_id) {
        senders.retain(|sender| !sender.same_channel(&out));
    }
    result
}

async fn read_hello(stream: &mut Reader) -> Result<ClientFrame, String> {
    let message = tokio::time::timeout(HANDSHAKE_TIMEOUT, stream.next())
        .await
        .map_err(|_| i18n::t("The attach handshake timed out"))?
        .ok_or_else(|| i18n::t("The connection closed before the handshake"))?
        .map_err(|error| error.to_string())?;
    let Message::Text(text) = message else {
        return Err(i18n::t("The first frame must be a hello message"));
    };
    serde_json::from_str(text.as_str()).map_err(|error| {
        i18n::t_args(
            "The hello message is not valid: {error}",
            &[("error", error.to_string())],
        )
    })
}

fn authenticate(
    state: &ServerState,
    nonce: &str,
    hello: ClientFrame,
) -> Result<Authenticated, String> {
    let ClientFrame::Hello {
        protocol_version,
        client_name,
        platform,
        app_version,
        public_key,
        pairing,
        signature,
    } = hello
    else {
        return Err(i18n::t("The first frame must be a hello message"));
    };
    if protocol_version != PROTOCOL_VERSION {
        return Err(i18n::t_args(
            "This node speaks attach protocol {supported}; the client sent {requested}",
            &[
                ("supported", PROTOCOL_VERSION.to_string()),
                ("requested", protocol_version.to_string()),
            ],
        ));
    }
    decode_fixed::<KEY_LEN>(&public_key)?;
    crate::identity::verify(
        &public_key,
        &hello_signing_message(protocol_version, nonce, &public_key),
        &signature,
    )?;

    match state.devices.find_by_public_key(&public_key) {
        Some(device) => {
            if let Some(proof) = pairing {
                let session = state
                    .pairings
                    .reserve(&proof.pairing_id, &proof.secret)?
                    .ok_or_else(|| i18n::t("The connection link is invalid or expired"))?;
                let _ = state.devices.update(
                    &device.id,
                    session.label.as_deref(),
                    Some(session.role),
                    true,
                );
                let _ = state.pairings.attach_device(&session.id, &device.id);
                return Ok(Authenticated {
                    device_id: device.id,
                    role: session.role,
                    public_key,
                });
            }
            let _ = state.devices.update(&device.id, None, None, true);
            Ok(Authenticated {
                device_id: device.id,
                role: device.role,
                public_key,
            })
        }
        None => {
            let proof: PairingProof = pairing.ok_or_else(|| {
                i18n::t("This device is not paired with the node; use a connection link")
            })?;
            let session = state
                .pairings
                .reserve(&proof.pairing_id, &proof.secret)?
                .ok_or_else(|| i18n::t("The connection link is invalid or expired"))?;

            let device_id = format!("dev_{}", uuid::Uuid::new_v4().simple());
            let name = session
                .label
                .as_deref()
                .map(str::trim)
                .filter(|label| !label.is_empty())
                .map(|label| cap(label, 80))
                .or_else(|| {
                    let name = client_name.trim();
                    (!name.is_empty()).then(|| cap(name, 80))
                })
                .unwrap_or_else(|| i18n::t("Device"));
            let record = DeviceRecord {
                id: device_id.clone(),
                name,
                platform: cap(platform.trim(), 40),
                app_version: app_version
                    .map(|version| cap(version.trim(), 40))
                    .filter(|version| !version.is_empty()),
                public_key: public_key.clone(),
                role: session.role,
                created_at: now_rfc3339(),
                last_seen_at: Some(now_rfc3339()),
            };
            if let Err(error) = state.devices.register(record) {
                state.pairings.release(&session.id);
                return Err(error);
            }
            if let Err(error) = state.pairings.attach_device(&session.id, &device_id) {
                let _ = state.devices.revoke(&device_id);
                return Err(error);
            }
            Ok(Authenticated {
                device_id,
                role: session.role,
                public_key,
            })
        }
    }
}

struct Connection {
    state: Arc<ServerState>,
    device_id: String,
    role: PeerRole,
    out: Outbound,
    subscriptions: HashMap<String, u64>,
    close_requested: bool,
}

struct CommandFailure {
    code: &'static str,
    message: String,
}

impl CommandFailure {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl Connection {
    async fn read_loop(&mut self, stream: &mut Reader) -> Result<(), String> {
        while let Some(message) = stream.next().await {
            let message = message.map_err(|error| error.to_string())?;
            match message {
                Message::Text(text) => {
                    let frame: ClientFrame = match serde_json::from_str(text.as_str()) {
                        Ok(frame) => frame,
                        Err(error) => {
                            self.send_error(
                                error_code::BAD_REQUEST,
                                &i18n::t_args(
                                    "The frame is not valid JSON: {error}",
                                    &[("error", error.to_string())],
                                ),
                            );
                            break;
                        }
                    };
                    match frame {
                        ClientFrame::Hello { .. } => {
                            self.send_error(
                                error_code::BAD_REQUEST,
                                &i18n::t("This connection is already authenticated"),
                            );
                            break;
                        }
                        ClientFrame::Command {
                            command_id,
                            expires_at,
                            command,
                        } => {
                            self.handle_command(command_id, expires_at, command).await;
                            if self.close_requested {
                                break;
                            }
                        }
                    }
                }
                Message::Ping(payload) => {
                    let _ = self.out.send(Message::Pong(payload));
                }
                Message::Close(_) => break,
                Message::Binary(_) => {
                    self.send_error(
                        error_code::BAD_REQUEST,
                        &i18n::t("Binary frames are not supported"),
                    );
                    break;
                }
                _ => {}
            }
        }
        Ok(())
    }

    async fn handle_command(&mut self, command_id: String, expires_at: String, command: Command) {
        if self.role == PeerRole::View && command.is_mutation() {
            self.send_result(
                &command_id,
                Err(CommandFailure::new(
                    error_code::VIEW_ONLY,
                    i18n::t("This device is attached read-only"),
                )),
            );
            return;
        }
        if let Some(stored) = self.state.commands.lookup(&command_id) {
            if stored.device_id != self.device_id {
                self.send_result(
                    &command_id,
                    Err(CommandFailure::new(
                        error_code::COMMAND_CONFLICT,
                        i18n::t("This command id belongs to another device"),
                    )),
                );
            } else {
                self.send_stored(command_id, stored);
            }
            return;
        }
        let expired = parse_time(&expires_at).is_none_or(|expires| expires <= chrono::Utc::now());
        if expired {
            self.send_result(
                &command_id,
                Err(CommandFailure::new(
                    error_code::COMMAND_EXPIRED,
                    i18n::t("This command expired before it reached the node"),
                )),
            );
            return;
        }

        let name = command.name();
        match self.execute(command).await {
            Ok(outcome) => {
                let outcome_value = serde_json::to_value(&outcome).ok();
                let _ = self.state.commands.record(StoredCommand {
                    command_id: command_id.clone(),
                    device_id: self.device_id.clone(),
                    expires_at: expires_at.clone(),
                    at: now_rfc3339(),
                    ok: true,
                    outcome: outcome_value,
                    code: None,
                    error: None,
                });
                send_frame(
                    &self.out,
                    &ServerFrame::CommandResult {
                        command_id,
                        ok: true,
                        outcome: Some(outcome),
                        code: None,
                        error: None,
                    },
                );
            }
            Err(failure) => {
                self.state.log.warn(&format!(
                    "attach: command {name} on device {} failed: {}",
                    self.device_id, failure.message
                ));
                let _ = self.state.commands.record(StoredCommand {
                    command_id: command_id.clone(),
                    device_id: self.device_id.clone(),
                    expires_at,
                    at: now_rfc3339(),
                    ok: false,
                    outcome: None,
                    code: Some(failure.code.to_string()),
                    error: Some(failure.message.clone()),
                });
                self.send_result(&command_id, Err(failure));
            }
        }
    }

    async fn execute(&mut self, command: Command) -> Result<CommandOutcome, CommandFailure> {
        match command {
            Command::SessionSubscribe { session_id, cursor } => {
                if self.state.node.session_view(&session_id).is_none() {
                    return Err(CommandFailure::new(
                        error_code::UNKNOWN_SESSION,
                        i18n::t_args("Unknown session: {id}", &[("id", session_id.clone())]),
                    ));
                }
                if let Some(previous) = self.subscriptions.remove(&session_id) {
                    self.state.hub.unsubscribe(previous);
                }
                let subscription = self
                    .state
                    .hub
                    .subscribe(&session_id, cursor, self.out.clone())
                    .map_err(|error| CommandFailure::new(error_code::INTERNAL, error))?;
                self.subscriptions.insert(session_id.clone(), subscription);
                Ok(CommandOutcome::Subscribed { session_id, cursor })
            }
            Command::SessionUnsubscribe { session_id } => {
                if let Some(subscription) = self.subscriptions.remove(&session_id) {
                    self.state.hub.unsubscribe(subscription);
                }
                Ok(CommandOutcome::Unsubscribed { session_id })
            }
            Command::DevicesList => Ok(CommandOutcome::Devices {
                devices: self.device_views(),
            }),
            Command::PairingsList => Ok(CommandOutcome::Pairings {
                pairings: self.state.pairings.list_pending(),
            }),
            Command::DeviceRevoke { device_id } => {
                let revoked = self
                    .state
                    .devices
                    .revoke(&device_id)
                    .map_err(|error| CommandFailure::new(error_code::INTERNAL, error))?;
                if revoked {
                    if let Some(senders) = self.state.active.lock().unwrap().remove(&device_id) {
                        for sender in senders {
                            if sender.same_channel(&self.out) {
                                self.close_requested = true;
                            } else {
                                let _ = sender.send(Message::Close(None));
                            }
                        }
                    }
                    self.state
                        .log
                        .info(&format!("attach: revoked device {device_id}"));
                }
                Ok(CommandOutcome::DeviceRevoked { revoked })
            }
            Command::PairingCancel { pairing_id } => {
                let cancelled = self
                    .state
                    .pairings
                    .cancel(&pairing_id)
                    .map_err(|error| CommandFailure::new(error_code::INTERNAL, error))?;
                Ok(CommandOutcome::PairingCancelled { cancelled })
            }
            other => {
                let node = self.state.node.clone();
                tokio::task::spawn_blocking(move || run_sync(&node, other))
                    .await
                    .map_err(|error| {
                        CommandFailure::new(
                            error_code::INTERNAL,
                            i18n::t_args(
                                "Background task failed: {error}",
                                &[("error", error.to_string())],
                            ),
                        )
                    })?
                    .map_err(|error| CommandFailure::new(error_code::COMMAND_FAILED, error))
            }
        }
    }

    fn device_views(&self) -> Vec<crate::protocol::DeviceInfo> {
        let active = self.state.active.lock().unwrap();
        self.state
            .devices
            .list()
            .into_iter()
            .map(|device| {
                let online = active
                    .get(&device.id)
                    .is_some_and(|senders| !senders.is_empty());
                device.view(online)
            })
            .collect()
    }

    fn send_result(&self, command_id: &str, result: Result<CommandOutcome, CommandFailure>) {
        match result {
            Ok(outcome) => send_frame(
                &self.out,
                &ServerFrame::CommandResult {
                    command_id: command_id.to_string(),
                    ok: true,
                    outcome: Some(outcome),
                    code: None,
                    error: None,
                },
            ),
            Err(failure) => send_frame(
                &self.out,
                &ServerFrame::CommandResult {
                    command_id: command_id.to_string(),
                    ok: false,
                    outcome: None,
                    code: Some(failure.code.to_string()),
                    error: Some(failure.message),
                },
            ),
        }
    }

    fn send_stored(&self, command_id: String, stored: StoredCommand) {
        let outcome = stored
            .outcome
            .and_then(|value| serde_json::from_value::<CommandOutcome>(value).ok());
        send_frame(
            &self.out,
            &ServerFrame::CommandResult {
                command_id,
                ok: stored.ok,
                outcome,
                code: stored.code,
                error: stored.error,
            },
        );
    }

    fn send_error(&self, code: &str, message: &str) {
        send_frame(
            &self.out,
            &ServerFrame::Error {
                code: code.to_string(),
                message: message.to_string(),
            },
        );
    }
}

fn cap(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

fn run_sync(node: &Node, command: Command) -> Result<CommandOutcome, String> {
    match command {
        Command::Ping => Ok(CommandOutcome::Pong),
        Command::Bootstrap => Ok(CommandOutcome::Bootstrap {
            bootstrap: node.snapshot(),
        }),
        Command::SessionList => Ok(CommandOutcome::SessionList {
            sessions: node.list_sessions(),
        }),
        Command::SessionGet { session_id } => node
            .get_session(&session_id)
            .map(|detail| CommandOutcome::SessionGet { detail }),
        Command::SessionCreate { title } => node
            .create_session(title.as_deref())
            .map(|session| CommandOutcome::SessionCreated { session }),
        Command::SessionRename { session_id, title } => {
            node.rename_session(&session_id, &title)?;
            Ok(CommandOutcome::SessionRenamed)
        }
        Command::SessionDelete { session_id } => node
            .delete_session(&session_id)
            .map(|deleted| CommandOutcome::SessionDeleted { deleted }),
        Command::MessageSend {
            session_id,
            text,
            provider_id,
            model,
            thinking,
            attachment_ids,
        } => node
            .send_message(
                &session_id,
                &text,
                SendOptions {
                    provider_id: provider_id.as_deref(),
                    model: model.as_deref(),
                    thinking: thinking.as_deref(),
                    attachment_ids: &attachment_ids,
                    fusion: true,
                    skill: None,
                },
            )
            .map(|run_id| CommandOutcome::MessageSent { run_id }),
        Command::RunCancel { run_id } => Ok(CommandOutcome::RunCancelled {
            cancelled: node.cancel_run(&run_id),
        }),
        Command::ApprovalResolve {
            approval_id,
            approved,
            note,
        } => {
            node.approve(&approval_id, approved, note)?;
            Ok(CommandOutcome::ApprovalResolved)
        }
        Command::SessionSubscribe { .. }
        | Command::SessionUnsubscribe { .. }
        | Command::DevicesList
        | Command::DeviceRevoke { .. }
        | Command::PairingsList
        | Command::PairingCancel { .. } => {
            Err(i18n::t("This command is handled by the attach server"))
        }
    }
}

fn candidate_urls(listen: SocketAddr, advertise: &[String]) -> Result<(Vec<String>, bool), String> {
    let port = listen.port();
    let urls: Vec<String> = if advertise.is_empty() {
        let mut urls = Vec::new();
        let ip = listen.ip();
        if ip.is_loopback() {
            urls.push(url_for(ip, port));
        } else if ip.is_unspecified() {
            let loopback = if ip.is_ipv6() {
                IpAddr::V6(Ipv6Addr::LOCALHOST)
            } else {
                IpAddr::V4(Ipv4Addr::LOCALHOST)
            };
            urls.push(url_for(loopback, port));
            if let Some(local) = detect_local_ip()
                && !local.is_loopback()
                && !local.is_unspecified()
            {
                urls.push(url_for(local, port));
            }
        } else {
            urls.push(url_for(ip, port));
        }
        urls
    } else {
        advertise
            .iter()
            .map(|value| normalize_advertised_url(value, port))
            .collect::<Result<Vec<_>, _>>()?
    };
    if urls.is_empty() {
        return Err(i18n::t("The attach server has no address to advertise"));
    }
    let lan_reachable = urls.iter().any(|url| !is_loopback_url(url));
    Ok((urls, lan_reachable))
}

fn url_for(ip: IpAddr, port: u16) -> String {
    match ip {
        IpAddr::V4(ip) => format!("wss://{ip}:{port}{ATTACH_PATH}"),
        IpAddr::V6(ip) => format!("wss://[{ip}]:{port}{ATTACH_PATH}"),
    }
}

fn normalize_advertised_url(value: &str, default_port: u16) -> Result<String, String> {
    let trimmed = value.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(i18n::t("An advertised attach address is empty"));
    }
    let rest = if let Some(rest) = trimmed.strip_prefix("wss://") {
        rest
    } else if trimmed.contains("://") {
        return Err(i18n::t_args(
            "Attach addresses must use wss://: {value}",
            &[("value", trimmed.to_string())],
        ));
    } else {
        trimmed
    };
    let host_port = rest.split('/').next().unwrap_or_default();
    if host_port.is_empty() {
        return Err(i18n::t_args(
            "Attach address has no host: {value}",
            &[("value", trimmed.to_string())],
        ));
    }
    let with_port = if host_port.starts_with('[') {
        if host_port.contains("]:") {
            host_port.to_string()
        } else {
            format!("{host_port}:{default_port}")
        }
    } else if host_port.contains(':') {
        host_port.to_string()
    } else {
        format!("{host_port}:{default_port}")
    };
    Ok(format!("wss://{with_port}{ATTACH_PATH}"))
}

fn host_part(url: &str) -> &str {
    url.trim_start_matches("wss://")
        .split('/')
        .next()
        .unwrap_or_default()
        .split('?')
        .next()
        .unwrap_or_default()
}

fn is_loopback_url(url: &str) -> bool {
    let host = host_part(url);
    if let Some(rest) = host.strip_prefix('[') {
        let Some((addr, _)) = rest.split_once(']') else {
            return false;
        };
        return addr
            .parse::<IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false);
    }
    let host = host.split(':').next().unwrap_or_default();
    host == "localhost"
        || host
            .parse::<IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false)
}

fn detect_local_ip() -> Option<IpAddr> {
    let socket = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(203, 0, 113, 1), 9)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    if ip.is_unspecified() || ip.is_loopback() {
        return None;
    }
    Some(ip)
}

pub fn server_info(data_dir: &Path) -> Result<ServerInfo, String> {
    read_server_info(&server_info_path(&attach_dir(data_dir)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidate_urls_follow_the_bound_address() {
        let (urls, lan) = candidate_urls("127.0.0.1:7777".parse().unwrap(), &[]).unwrap();
        assert_eq!(urls, vec!["wss://127.0.0.1:7777/v1/attach"]);
        assert!(!lan);

        let (urls, lan) = candidate_urls("0.0.0.0:7000".parse().unwrap(), &[]).unwrap();
        assert_eq!(urls[0], "wss://127.0.0.1:7000/v1/attach");
        assert_eq!(lan, urls.len() > 1);

        let (urls, _) = candidate_urls("[::]:7000".parse().unwrap(), &[]).unwrap();
        assert_eq!(urls[0], "wss://[::1]:7000/v1/attach");
    }

    #[test]
    fn advertised_urls_are_normalized() {
        let (urls, lan) = candidate_urls(
            "127.0.0.1:7777".parse().unwrap(),
            &[
                "192.168.1.5".to_string(),
                "wss://node.example:9000".to_string(),
            ],
        )
        .unwrap();
        assert_eq!(urls[0], "wss://192.168.1.5:7777/v1/attach");
        assert_eq!(urls[1], "wss://node.example:9000/v1/attach");
        assert!(lan);
        assert!(candidate_urls("127.0.0.1:1".parse().unwrap(), &["ws://x".to_string()]).is_err());
    }

    #[test]
    fn loopback_urls_are_detected() {
        assert!(is_loopback_url("wss://127.0.0.1:1/v1/attach"));
        assert!(is_loopback_url("wss://[::1]:1/v1/attach"));
        assert!(is_loopback_url("wss://localhost:1/v1/attach"));
        assert!(!is_loopback_url("wss://192.168.1.2:1/v1/attach"));
    }
}
