use std::path::Path;
use std::time::Duration;

use phi_attach::{
    AttachConnection, ClientStore, Command, CommandOutcome, ServerFrame, pair, request_invite,
};
use phi_i18n as i18n;

use crate::cli::{AttachArgs, GlobalOptions};

use super::support::print_json;

pub(super) async fn run(global: GlobalOptions, args: AttachArgs) -> Result<i32, String> {
    match args {
        AttachArgs::Pair { link, name } => {
            let server = pair(&global.data_dir, &link, name.as_deref())
                .await
                .map_err(|error| error.to_string())?;
            print_json(&serde_json::json!({
                "type": "attach.paired",
                "server": server,
            }))?;
            eprintln!(
                "[phi-headless] {}",
                i18n::t_args(
                    "Paired with {node} as {role}",
                    &[
                        ("node", server.node_id.clone()),
                        ("role", server.role.as_str().to_string()),
                    ],
                )
            );
            Ok(0)
        }
        AttachArgs::Servers => {
            let servers = ClientStore::new(&global.data_dir).servers()?;
            print_json(&serde_json::json!({
                "type": "attach.servers",
                "servers": servers,
            }))?;
            Ok(0)
        }
        AttachArgs::Invite {
            label,
            role,
            ttl_secs,
        } => {
            let invite = request_invite(
                &global.data_dir,
                label.as_deref(),
                role,
                ttl_secs.map(Duration::from_secs),
            )
            .await?;
            eprintln!(
                "[phi-headless] {}",
                i18n::t("Connection link (single use):")
            );
            eprintln!("{}", invite.link);
            if !invite.lan_reachable {
                eprintln!(
                    "[phi-headless] {}",
                    i18n::t(
                        "The node is bound to loopback; other devices cannot reach it. Start `serve --lan` to allow LAN attach."
                    )
                );
            }
            print_json(&serde_json::json!({
                "type": "attach.invite",
                "link": invite.link,
                "lanReachable": invite.lan_reachable,
            }))?;
            Ok(0)
        }
        args => execute(global, args).await,
    }
}

async fn execute(global: GlobalOptions, args: AttachArgs) -> Result<i32, String> {
    let server_name = args.server().map(str::to_string);
    let mut connection = connect(&global.data_dir, server_name.as_deref()).await?;
    let result = dispatch(&mut connection, args).await;
    connection.close().await;
    result?;
    Ok(0)
}

async fn dispatch(connection: &mut AttachConnection, args: AttachArgs) -> Result<(), String> {
    match args {
        AttachArgs::Devices { .. } => match command(connection, Command::DevicesList).await? {
            CommandOutcome::Devices { devices } => print_json(&serde_json::json!({
                "type": "attach.devices",
                "devices": devices,
            })),
            other => Err(unexpected(other)),
        },
        AttachArgs::Revoke { device_id, .. } => {
            match command(
                connection,
                Command::DeviceRevoke {
                    device_id: device_id.clone(),
                },
            )
            .await?
            {
                CommandOutcome::DeviceRevoked { revoked } => print_json(&serde_json::json!({
                    "type": "attach.deviceRevoked",
                    "deviceId": device_id,
                    "revoked": revoked,
                })),
                other => Err(unexpected(other)),
            }
        }
        AttachArgs::Pairings { .. } => match command(connection, Command::PairingsList).await? {
            CommandOutcome::Pairings { pairings } => print_json(&serde_json::json!({
                "type": "attach.pairings",
                "pairings": pairings,
            })),
            other => Err(unexpected(other)),
        },
        AttachArgs::CancelPairing { pairing_id, .. } => {
            match command(
                connection,
                Command::PairingCancel {
                    pairing_id: pairing_id.clone(),
                },
            )
            .await?
            {
                CommandOutcome::PairingCancelled { cancelled } => print_json(&serde_json::json!({
                    "type": "attach.pairingCancelled",
                    "pairingId": pairing_id,
                    "cancelled": cancelled,
                })),
                other => Err(unexpected(other)),
            }
        }
        AttachArgs::Bootstrap { .. } => match command(connection, Command::Bootstrap).await? {
            CommandOutcome::Bootstrap { bootstrap } => print_json(&serde_json::json!({
                "type": "attach.bootstrap",
                "bootstrap": bootstrap,
            })),
            other => Err(unexpected(other)),
        },
        AttachArgs::Sessions { .. } => match command(connection, Command::SessionList).await? {
            CommandOutcome::SessionList { sessions } => print_json(&serde_json::json!({
                "type": "attach.sessions",
                "sessions": sessions,
            })),
            other => Err(unexpected(other)),
        },
        AttachArgs::Show { session_id, .. } => {
            match command(
                connection,
                Command::SessionGet {
                    session_id: session_id.clone(),
                },
            )
            .await?
            {
                CommandOutcome::SessionGet { detail } => print_json(&serde_json::json!({
                    "type": "attach.session",
                    "sessionId": session_id,
                    "detail": detail,
                })),
                other => Err(unexpected(other)),
            }
        }
        AttachArgs::Create { title, .. } => {
            match command(connection, Command::SessionCreate { title }).await? {
                CommandOutcome::SessionCreated { session } => print_json(&serde_json::json!({
                    "type": "attach.sessionCreated",
                    "session": session,
                })),
                other => Err(unexpected(other)),
            }
        }
        AttachArgs::Send {
            session_id,
            message,
            provider,
            model,
            thinking,
            ..
        } => {
            match command(
                connection,
                Command::MessageSend {
                    session_id: session_id.clone(),
                    text: message,
                    provider_id: provider,
                    model,
                    thinking,
                    attachment_ids: Vec::new(),
                },
            )
            .await?
            {
                CommandOutcome::MessageSent { run_id } => print_json(&serde_json::json!({
                    "type": "attach.messageSent",
                    "sessionId": session_id,
                    "runId": run_id,
                })),
                other => Err(unexpected(other)),
            }
        }
        AttachArgs::Approve {
            approval_id,
            approved,
            note,
            ..
        } => {
            match command(
                connection,
                Command::ApprovalResolve {
                    approval_id: approval_id.clone(),
                    approved,
                    note,
                },
            )
            .await?
            {
                CommandOutcome::ApprovalResolved => print_json(&serde_json::json!({
                    "type": "attach.approvalResolved",
                    "approvalId": approval_id,
                    "approved": approved,
                })),
                other => Err(unexpected(other)),
            }
        }
        AttachArgs::Cancel { run_id, .. } => {
            match command(
                connection,
                Command::RunCancel {
                    run_id: run_id.clone(),
                },
            )
            .await?
            {
                CommandOutcome::RunCancelled { cancelled } => print_json(&serde_json::json!({
                    "type": "attach.runCancelled",
                    "runId": run_id,
                    "cancelled": cancelled,
                })),
                other => Err(unexpected(other)),
            }
        }
        AttachArgs::Watch {
            session_id,
            cursor,
            once,
            ..
        } => watch(connection, session_id, cursor, once).await,
        AttachArgs::Pair { .. } | AttachArgs::Servers | AttachArgs::Invite { .. } => {
            Err(i18n::t("This attach command does not need a connection"))
        }
    }
}

async fn watch(
    connection: &mut AttachConnection,
    session_id: String,
    cursor: u64,
    once: bool,
) -> Result<(), String> {
    match command(
        connection,
        Command::SessionSubscribe {
            session_id: session_id.clone(),
            cursor,
        },
    )
    .await?
    {
        CommandOutcome::Subscribed { .. } => {}
        other => return Err(unexpected(other)),
    }
    eprintln!(
        "[phi-headless] {}",
        i18n::t_args(
            "Streaming events for session {id}; press Ctrl+C to stop",
            &[("id", session_id.clone())],
        )
    );
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => break,
            frame = connection.next_frame(Duration::from_secs(3600)) => {
                let frame = frame.map_err(|error| error.to_string())?;
                print_json(&frame)?;
                if once && matches!(frame, ServerFrame::Event { .. }) {
                    break;
                }
            }
        }
    }
    Ok(())
}

async fn connect(data_dir: &Path, server_name: Option<&str>) -> Result<AttachConnection, String> {
    let store = ClientStore::new(data_dir);
    let paired = store.server(server_name)?;
    phi_attach::client::connect(data_dir, &paired)
        .await
        .map_err(|error| error.to_string())
}

async fn command(
    connection: &mut AttachConnection,
    command: Command,
) -> Result<CommandOutcome, String> {
    connection
        .command(command)
        .await
        .map_err(|error| error.to_string())
}

fn unexpected(outcome: CommandOutcome) -> String {
    i18n::t_args(
        "The node answered with an unexpected result: {outcome}",
        &[("outcome", format!("{outcome:?}"))],
    )
}
