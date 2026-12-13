use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use phi_attach::{
    AttachConnection, AttachHub, AttachServer, AttachServerConfig, ClientStore, Command,
    CommandOutcome, PairedServer, PairingLink, PeerRole, ServerFrame, pair,
};
use phi_domain::view::SessionSummary;
use phi_node::{Node, NodeConfig, compose};

const TEST_TIMEOUT: Duration = Duration::from_secs(90);

struct Fixture {
    node: Arc<Node>,
    server: AttachServer,
    root: PathBuf,
    client_dir: PathBuf,
}

impl Fixture {
    async fn start(name: &str, listen: SocketAddr) -> Self {
        let root =
            std::env::temp_dir().join(format!("phi-attach-it-{name}-{}", uuid::Uuid::new_v4()));
        let data_dir = root.join("node");
        let workspace = root.join("workspace");
        std::fs::create_dir_all(&workspace).unwrap();
        let hub = AttachHub::new();
        let node = compose(NodeConfig {
            data_dir,
            workspace: Some(workspace),
            fallback_workspace: None,
            event_sinks: vec![hub.clone()],
            stream_sink: Some(hub.clone()),
            language: Some("en".to_string()),
            writable: true,
        })
        .unwrap();
        let server = AttachServer::start(
            node.clone(),
            hub,
            AttachServerConfig {
                listen,
                advertise_addresses: Vec::new(),
                pairing_ttl: Duration::from_secs(120),
            },
        )
        .await
        .unwrap();
        let client_dir = root.join("client");
        Self {
            node,
            server,
            root,
            client_dir,
        }
    }

    async fn close(self) {
        self.server.shutdown().await;
        let _ = std::fs::remove_dir_all(&self.root);
    }

    async fn pair(&self, role: PeerRole, name: &str) -> PairedServer {
        self.pair_into(&self.client_dir, role, name).await
    }

    async fn pair_into(&self, client_dir: &Path, role: PeerRole, name: &str) -> PairedServer {
        let link = self
            .server
            .create_invite(Some("Test device"), role, None)
            .unwrap();
        pair(client_dir, &link, Some(name)).await.unwrap()
    }

    async fn connect(&self, server: &PairedServer) -> AttachConnection {
        self.connect_from(&self.client_dir, server).await
    }

    async fn connect_from(&self, client_dir: &Path, server: &PairedServer) -> AttachConnection {
        phi_attach::client::connect(client_dir, server)
            .await
            .unwrap()
    }
}

fn outcome_session(outcome: CommandOutcome) -> SessionSummary {
    match outcome {
        CommandOutcome::SessionCreated { session } => session,
        other => panic!("expected SessionCreated, got {other:?}"),
    }
}

async fn next_event(
    connection: &mut AttachConnection,
    session_id: &str,
) -> phi_kernel::event_bus::EventRecord {
    loop {
        match connection
            .next_frame(Duration::from_secs(10))
            .await
            .expect("frame")
        {
            ServerFrame::Event { record } => {
                if record.aggregate_id == session_id {
                    return record;
                }
            }
            ServerFrame::Stream { .. } | ServerFrame::Pong => {}
            other => panic!("expected an event, got {other:?}"),
        }
    }
}

fn past_timestamp() -> String {
    (chrono::Utc::now() - chrono::Duration::minutes(1))
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn future_timestamp(seconds: i64) -> String {
    (chrono::Utc::now() + chrono::Duration::seconds(seconds))
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

#[tokio::test]
async fn pair_query_and_stream_over_loopback() {
    tokio::time::timeout(TEST_TIMEOUT, async {
        let fixture = Fixture::start("query", "127.0.0.1:0".parse().unwrap()).await;

        let paired = fixture.pair(PeerRole::Control, "Laptop").await;
        assert_eq!(paired.node_id, fixture.node.node_id());
        assert_eq!(paired.role, PeerRole::Control);
        assert!(!paired.device_id.is_empty());
        assert_eq!(
            ClientStore::new(&fixture.client_dir)
                .servers()
                .unwrap()
                .len(),
            1
        );

        let mut client = fixture.connect(&paired).await;
        let bootstrap = match client.command(Command::Bootstrap).await.unwrap() {
            CommandOutcome::Bootstrap { bootstrap } => bootstrap,
            other => panic!("expected Bootstrap, got {other:?}"),
        };
        assert_eq!(bootstrap.node_id, fixture.node.node_id());
        assert_eq!(bootstrap.mode, "Normal");
        assert!(
            bootstrap.sessions.is_empty(),
            "attach bootstrap must not create sessions"
        );

        let session = outcome_session(
            client
                .command(Command::SessionCreate {
                    title: Some("Stream test".to_string()),
                })
                .await
                .unwrap(),
        );
        assert_eq!(session.title, "Stream test");

        let subscribed = client
            .command(Command::SessionSubscribe {
                session_id: session.id.clone(),
                cursor: 0,
            })
            .await
            .unwrap();
        match subscribed {
            CommandOutcome::Subscribed { session_id, cursor } => {
                assert_eq!(session_id, session.id);
                assert_eq!(cursor, 0);
            }
            other => panic!("expected Subscribed, got {other:?}"),
        }

        let first = next_event(&mut client, &session.id).await;
        assert_eq!(first.payload["type"], "SessionStarted");
        let cursor = first.seq;

        client
            .command(Command::SessionRename {
                session_id: session.id.clone(),
                title: "Renamed".to_string(),
            })
            .await
            .unwrap();
        let renamed = next_event(&mut client, &session.id).await;
        assert_eq!(renamed.payload["type"], "SessionRenamed");
        assert_eq!(renamed.payload["title"], "Renamed");
        assert!(renamed.seq > cursor);

        client.close().await;
        fixture.close().await;
    })
    .await
    .expect("test timed out");
}

#[tokio::test]
async fn command_ids_are_idempotent_and_expire() {
    tokio::time::timeout(TEST_TIMEOUT, async {
        let fixture = Fixture::start("dedup", "127.0.0.1:0".parse().unwrap()).await;
        let paired = fixture.pair(PeerRole::Control, "Laptop").await;
        let mut client = fixture.connect(&paired).await;

        let command_id = "cmd_fixed_for_test";
        let expires_at = future_timestamp(300);
        let first = client
            .command_with_id(
                command_id,
                &expires_at,
                Command::SessionCreate {
                    title: Some("Only once".to_string()),
                },
            )
            .await
            .unwrap();
        let second = client
            .command_with_id(
                command_id,
                &expires_at,
                Command::SessionCreate {
                    title: Some("Only once".to_string()),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            outcome_session(first).id,
            outcome_session(second).id,
            "a resend returns the original result"
        );
        let created = fixture
            .node
            .list_sessions()
            .into_iter()
            .filter(|session| session.title == "Only once")
            .count();
        assert_eq!(created, 1, "the command executed exactly once");

        let error = client
            .command_with_id(
                "cmd_expired_for_test",
                &past_timestamp(),
                Command::SessionCreate {
                    title: Some("Too late".to_string()),
                },
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, "command_expired", "{error}");
        assert!(
            fixture
                .node
                .list_sessions()
                .iter()
                .all(|session| session.title != "Too late"),
            "an expired command has no side effect"
        );

        client.close().await;
        fixture.close().await;
    })
    .await
    .expect("test timed out");
}

#[tokio::test]
async fn view_devices_cannot_mutate_and_can_be_revoked() {
    tokio::time::timeout(TEST_TIMEOUT, async {
        let fixture = Fixture::start("roles", "127.0.0.1:0".parse().unwrap()).await;
        let control_dir = fixture.root.join("client-control");
        let view_dir = fixture.root.join("client-view");
        let control_server = fixture
            .pair_into(&control_dir, PeerRole::Control, "Owner")
            .await;
        let view_server = fixture.pair_into(&view_dir, PeerRole::View, "Viewer").await;
        let mut control = fixture.connect_from(&control_dir, &control_server).await;
        let mut viewer = fixture.connect_from(&view_dir, &view_server).await;

        let bootstrap = match viewer.command(Command::Bootstrap).await.unwrap() {
            CommandOutcome::Bootstrap { bootstrap } => bootstrap,
            other => panic!("expected Bootstrap, got {other:?}"),
        };
        assert_eq!(bootstrap.node_id, fixture.node.node_id());
        assert!(
            fixture.node.list_sessions().is_empty(),
            "a view device's bootstrap has no side effects"
        );

        let error = viewer
            .command(Command::SessionCreate { title: None })
            .await
            .unwrap_err();
        assert_eq!(error.code, "view_only", "{error}");

        let devices = match control.command(Command::DevicesList).await.unwrap() {
            CommandOutcome::Devices { devices } => devices,
            other => panic!("expected Devices, got {other:?}"),
        };
        assert_eq!(devices.len(), 2);
        let viewer_device = devices
            .iter()
            .find(|device| device.role == PeerRole::View)
            .expect("view device is listed");
        assert!(viewer_device.online);

        let revoked = match control
            .command(Command::DeviceRevoke {
                device_id: viewer_device.id.clone(),
            })
            .await
            .unwrap()
        {
            CommandOutcome::DeviceRevoked { revoked } => revoked,
            other => panic!("expected DeviceRevoked, got {other:?}"),
        };
        assert!(revoked);

        assert!(
            viewer.command(Command::Ping).await.is_err(),
            "revocation closes the live connection"
        );
        let error = phi_attach::client::connect(&view_dir, &view_server)
            .await
            .unwrap_err();
        assert_eq!(error.code, "unauthorized", "{error}");

        control.close().await;
        fixture.close().await;
    })
    .await
    .expect("test timed out");
}

#[tokio::test]
async fn bad_pairing_secret_and_tls_pins_are_rejected() {
    tokio::time::timeout(TEST_TIMEOUT, async {
        let fixture = Fixture::start("pins", "127.0.0.1:0".parse().unwrap()).await;

        let link = fixture
            .server
            .create_invite(None, PeerRole::Control, None)
            .unwrap();
        let mut parsed = PairingLink::parse(&link).unwrap();
        parsed.secret = phi_attach::identity::encode(&[9u8; 32]);
        let bad_secret = parsed.encode();
        let error = pair(&fixture.client_dir, &bad_secret, None)
            .await
            .unwrap_err();
        assert_eq!(error.code, "unauthorized", "{error}");

        let mut parsed = PairingLink::parse(&link).unwrap();
        parsed.tls_fingerprint = "00".repeat(32);
        let bad_tls = parsed.encode();
        let error = pair(&fixture.client_dir, &bad_tls, None).await.unwrap_err();
        assert_eq!(error.code, "connection", "{error}");

        let paired = pair(&fixture.client_dir, &link, Some("Laptop"))
            .await
            .unwrap();
        assert_eq!(paired.node_id, fixture.node.node_id());

        fixture.close().await;
    })
    .await
    .expect("test timed out");
}

#[tokio::test]
async fn subscriptions_resume_from_the_cursor() {
    tokio::time::timeout(TEST_TIMEOUT, async {
        let fixture = Fixture::start("resume", "127.0.0.1:0".parse().unwrap()).await;
        let paired = fixture.pair(PeerRole::Control, "Laptop").await;
        let mut client = fixture.connect(&paired).await;

        let session = outcome_session(
            client
                .command(Command::SessionCreate {
                    title: Some("Resume".to_string()),
                })
                .await
                .unwrap(),
        );
        client
            .command(Command::SessionRename {
                session_id: session.id.clone(),
                title: "First rename".to_string(),
            })
            .await
            .unwrap();

        client
            .command(Command::SessionSubscribe {
                session_id: session.id.clone(),
                cursor: 0,
            })
            .await
            .unwrap();
        let mut last_seq = 0;
        let mut saw_first_rename = false;
        while !saw_first_rename {
            let record = next_event(&mut client, &session.id).await;
            last_seq = record.seq;
            saw_first_rename = record.payload["type"] == "SessionRenamed";
        }
        client
            .command(Command::SessionUnsubscribe {
                session_id: session.id.clone(),
            })
            .await
            .unwrap();
        client.close().await;

        client = fixture.connect(&paired).await;
        client
            .command(Command::SessionRename {
                session_id: session.id.clone(),
                title: "Second rename".to_string(),
            })
            .await
            .unwrap();
        client
            .command(Command::SessionSubscribe {
                session_id: session.id.clone(),
                cursor: last_seq,
            })
            .await
            .unwrap();

        let resumed = next_event(&mut client, &session.id).await;
        assert!(resumed.seq > last_seq);
        assert_eq!(resumed.payload["type"], "SessionRenamed");
        assert_eq!(resumed.payload["title"], "Second rename");

        client.close().await;
        fixture.close().await;
    })
    .await
    .expect("test timed out");
}

#[tokio::test]
async fn lan_listener_still_offers_a_loopback_candidate() {
    tokio::time::timeout(TEST_TIMEOUT, async {
        let fixture = Fixture::start("lan", "0.0.0.0:0".parse().unwrap()).await;
        assert!(
            fixture.server.urls()[0].starts_with("wss://127.0.0.1:"),
            "loopback is the first candidate: {:?}",
            fixture.server.urls()
        );
        assert_eq!(
            fixture.server.lan_reachable(),
            fixture.server.urls().len() > 1
        );

        let paired = fixture.pair(PeerRole::Control, "Same machine").await;
        let mut client = fixture.connect(&paired).await;
        match client.command(Command::Ping).await.unwrap() {
            CommandOutcome::Pong => {}
            other => panic!("expected Pong, got {other:?}"),
        }
        client.close().await;
        fixture.close().await;
    })
    .await
    .expect("test timed out");
}

#[tokio::test]
async fn invite_requests_are_served_from_the_control_directory() {
    tokio::time::timeout(TEST_TIMEOUT, async {
        let fixture = Fixture::start("invite", "127.0.0.1:0".parse().unwrap()).await;

        let invite = phi_attach::request_invite(
            fixture.node.data_dir(),
            Some("Phone"),
            PeerRole::View,
            Some(Duration::from_secs(60)),
        )
        .await
        .unwrap();
        assert!(invite.link.starts_with("phi1."));
        let parsed = PairingLink::parse(&invite.link).unwrap();
        assert_eq!(parsed.node_id, fixture.node.node_id());

        let paired = pair(&fixture.client_dir, &invite.link, Some("Phone"))
            .await
            .unwrap();
        assert_eq!(paired.role, PeerRole::View);

        let mut client = fixture.connect(&paired).await;
        match client.command(Command::Bootstrap).await.unwrap() {
            CommandOutcome::Bootstrap { bootstrap } => {
                assert_eq!(bootstrap.node_id, fixture.node.node_id());
            }
            other => panic!("expected Bootstrap, got {other:?}"),
        }
        let error = client
            .command(Command::SessionCreate { title: None })
            .await
            .unwrap_err();
        assert_eq!(error.code, "view_only", "{error}");

        client.close().await;
        fixture.close().await;
    })
    .await
    .expect("test timed out");
}

#[tokio::test]
async fn tampered_pins_are_rejected_on_reconnect() {
    tokio::time::timeout(TEST_TIMEOUT, async {
        let fixture = Fixture::start("tamper", "127.0.0.1:0".parse().unwrap()).await;
        let paired = fixture.pair(PeerRole::Control, "Laptop").await;
        let store = ClientStore::new(&fixture.client_dir);

        let mut wrong_key = paired.clone();
        wrong_key.server_public_key = phi_attach::identity::encode(&[4u8; 32]);
        store.save_server(wrong_key.clone()).unwrap();
        let error = phi_attach::client::connect(&fixture.client_dir, &wrong_key)
            .await
            .unwrap_err();
        assert_eq!(error.code, "identity", "{error}");

        let mut wrong_tls = paired.clone();
        wrong_tls.tls_fingerprint = "11".repeat(32);
        store.save_server(wrong_tls.clone()).unwrap();
        let error = phi_attach::client::connect(&fixture.client_dir, &wrong_tls)
            .await
            .unwrap_err();
        assert_eq!(error.code, "connection", "{error}");

        store.save_server(paired.clone()).unwrap();
        let mut client = fixture.connect(&paired).await;
        client.command(Command::Ping).await.unwrap();
        client.close().await;
        fixture.close().await;
    })
    .await
    .expect("test timed out");
}
