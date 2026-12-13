use std::sync::Arc;
use std::time::Duration;

use phi_attach::{AttachHub, AttachServer, AttachServerConfig};
use phi_i18n as i18n;
use phi_kernel::event_bus::{EventRecord, EventSink};
use phi_node::{NodeConfig, compose};

use crate::cli::{GlobalOptions, ServeArgs};

use super::support::print_json;

struct SettleSignal(tokio::sync::mpsc::UnboundedSender<String>);

impl EventSink for SettleSignal {
    fn on_event(&self, record: &EventRecord) {
        if record
            .payload
            .get("type")
            .and_then(serde_json::Value::as_str)
            == Some("RunSucceeded")
        {
            let _ = self.0.send(record.aggregate_id.clone());
        }
    }
}

pub(super) async fn serve(global: GlobalOptions, args: ServeArgs) -> Result<i32, String> {
    let (settle_tx, mut settle_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    let hub = AttachHub::new();
    let sinks: Vec<Arc<dyn EventSink>> = vec![hub.clone(), Arc::new(SettleSignal(settle_tx))];
    let node = compose(NodeConfig {
        data_dir: global.data_dir.clone(),
        workspace: global.workspace.clone(),
        fallback_workspace: None,
        event_sinks: sinks,
        stream_sink: Some(hub.clone()),
        language: global.language.clone(),
        writable: true,
    })?;

    let server = AttachServer::start(
        node.clone(),
        hub,
        AttachServerConfig {
            listen: args.listen,
            advertise_addresses: args.public_addrs.clone(),
            pairing_ttl: Duration::from_secs(args.pairing_ttl_secs.unwrap_or(10 * 60).max(1)),
        },
    )
    .await?;

    if !global.quiet {
        print_json(&serde_json::json!({
            "type": "attach.listening",
            "nodeId": server.node_id(),
            "addresses": server.urls(),
            "lanReachable": server.lan_reachable(),
            "fingerprint": server.fingerprint(),
            "tlsFingerprint": server.tls_fingerprint(),
        }))?;
    }

    let link = server.create_invite(args.pairing_label.as_deref(), args.pairing_role, None)?;
    eprintln!(
        "[phi-headless] {}",
        i18n::t_args(
            "Attach server for node {node} is listening",
            &[("node", server.node_id().to_string())],
        )
    );
    if server.lan_reachable() {
        eprintln!(
            "[phi-headless] {}",
            i18n::t("Reachable from this machine and the local network")
        );
        if args.listen.ip().is_loopback() {
            eprintln!(
                "[phi-headless] {}",
                i18n::t(
                    "The node listens on loopback but the link advertises a network address; only a local proxy on that address will be reachable."
                )
            );
        }
    } else {
        eprintln!(
            "[phi-headless] {}",
            i18n::t("Reachable from this machine only; start with --lan to allow LAN attach")
        );
    }
    eprintln!(
        "[phi-headless] {}",
        i18n::t("Connection link (single use):")
    );
    eprintln!("{link}");
    eprintln!(
        "[phi-headless] {}",
        i18n::t("Create another link with `attach invite --data-dir <server data dir>`")
    );

    let settle_node = node.clone();
    tokio::spawn(async move {
        while let Some(session) = settle_rx.recv().await {
            let _ = settle_node.settle_auxiliary(&session).await;
        }
    });

    tokio::signal::ctrl_c().await.map_err(|error| {
        i18n::t_args(
            "Failed to listen for Ctrl+C: {error}",
            &[("error", error.to_string())],
        )
    })?;
    eprintln!("[phi-headless] {}", i18n::t("Stopping the attach server"));
    server.shutdown().await;
    Ok(0)
}
