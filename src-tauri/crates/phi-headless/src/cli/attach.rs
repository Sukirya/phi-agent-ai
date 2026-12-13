use std::net::SocketAddr;

use phi_attach::PeerRole;
use phi_i18n as i18n;

use super::common::take_flag;

pub(crate) struct ServeArgs {
    pub(crate) listen: SocketAddr,
    pub(crate) public_addrs: Vec<String>,
    pub(crate) pairing_label: Option<String>,
    pub(crate) pairing_role: PeerRole,
    pub(crate) pairing_ttl_secs: Option<u64>,
}

pub(crate) fn parse_serve(rest: &[String]) -> Result<ServeArgs, String> {
    let mut listen: SocketAddr = "127.0.0.1:7777"
        .parse()
        .expect("default attach address is valid");
    let mut lan = false;
    let mut public_addrs = Vec::new();
    let mut pairing_label = None;
    let mut pairing_role = PeerRole::Control;
    let mut pairing_ttl_secs = None;

    let mut index = 0;
    while index < rest.len() {
        if let Some(value) = take_flag(rest, &mut index, "--listen")? {
            listen = value.parse::<SocketAddr>().map_err(|error| {
                i18n::t_args(
                    "Invalid listen address {value}: {error}",
                    &[("value", value.clone()), ("error", error.to_string())],
                )
            })?;
            continue;
        }
        if rest[index] == "--lan" {
            lan = true;
            index += 1;
            continue;
        }
        if let Some(value) = take_flag(rest, &mut index, "--public-addr")? {
            public_addrs.push(value);
            continue;
        }
        if let Some(value) = take_flag(rest, &mut index, "--pairing-label")? {
            pairing_label = Some(value);
            continue;
        }
        if let Some(value) = take_flag(rest, &mut index, "--pairing-role")? {
            pairing_role = PeerRole::parse(&value).ok_or_else(|| {
                i18n::t_args(
                    "Unknown pairing role {role}; expected control or view",
                    &[("role", value.clone())],
                )
            })?;
            continue;
        }
        if let Some(value) = take_flag(rest, &mut index, "--pairing-ttl-secs")? {
            pairing_ttl_secs = Some(value.parse::<u64>().map_err(|error| {
                i18n::t_args(
                    "Invalid pairing TTL {value}: {error}",
                    &[("value", value.clone()), ("error", error.to_string())],
                )
            })?);
            continue;
        }
        return Err(i18n::t_args(
            "Unexpected serve argument: {argument}",
            &[("argument", rest[index].clone())],
        ));
    }

    if lan {
        let port = listen.port();
        if listen.ip().is_loopback() || listen.ip().is_unspecified() {
            listen = SocketAddr::from(([0, 0, 0, 0], port));
        }
    }

    Ok(ServeArgs {
        listen,
        public_addrs,
        pairing_label,
        pairing_role,
        pairing_ttl_secs,
    })
}

pub(crate) enum AttachArgs {
    Pair {
        link: String,
        name: Option<String>,
    },
    Servers,
    Devices {
        server: Option<String>,
    },
    Revoke {
        device_id: String,
        server: Option<String>,
    },
    Pairings {
        server: Option<String>,
    },
    CancelPairing {
        pairing_id: String,
        server: Option<String>,
    },
    Bootstrap {
        server: Option<String>,
    },
    Sessions {
        server: Option<String>,
    },
    Show {
        session_id: String,
        server: Option<String>,
    },
    Create {
        title: Option<String>,
        server: Option<String>,
    },
    Send {
        session_id: String,
        message: String,
        provider: Option<String>,
        model: Option<String>,
        thinking: Option<String>,
        server: Option<String>,
    },
    Approve {
        approval_id: String,
        approved: bool,
        note: Option<String>,
        server: Option<String>,
    },
    Cancel {
        run_id: String,
        server: Option<String>,
    },
    Watch {
        session_id: String,
        cursor: u64,
        once: bool,
        server: Option<String>,
    },
    Invite {
        label: Option<String>,
        role: PeerRole,
        ttl_secs: Option<u64>,
    },
}

impl AttachArgs {
    pub(crate) fn server(&self) -> Option<&str> {
        match self {
            Self::Devices { server }
            | Self::Revoke { server, .. }
            | Self::Pairings { server }
            | Self::CancelPairing { server, .. }
            | Self::Bootstrap { server }
            | Self::Sessions { server }
            | Self::Show { server, .. }
            | Self::Create { server, .. }
            | Self::Send { server, .. }
            | Self::Approve { server, .. }
            | Self::Cancel { server, .. }
            | Self::Watch { server, .. } => server.as_deref(),
            Self::Pair { .. } | Self::Servers | Self::Invite { .. } => None,
        }
    }
}

pub(crate) fn parse_attach(rest: &[String]) -> Result<AttachArgs, String> {
    let Some(subcommand) = rest.first() else {
        return Err(i18n::t(
            "Missing attach subcommand (pair, servers, devices, sessions, …)",
        ));
    };
    let args = &rest[1..];
    match subcommand.as_str() {
        "pair" => {
            let mut link = None;
            let mut name = None;
            let mut index = 0;
            while index < args.len() {
                if let Some(value) = take_flag(args, &mut index, "--link")? {
                    link = Some(value);
                    continue;
                }
                if let Some(value) = take_flag(args, &mut index, "--name")? {
                    name = Some(value);
                    continue;
                }
                if !args[index].starts_with('-') && link.is_none() {
                    link = Some(args[index].clone());
                    index += 1;
                    continue;
                }
                return Err(unexpected(args, index));
            }
            Ok(AttachArgs::Pair {
                link: link.ok_or_else(|| i18n::t("Missing connection link (--link)"))?,
                name,
            })
        }
        "servers" => {
            no_arguments(args)?;
            Ok(AttachArgs::Servers)
        }
        "invite" => {
            let mut label = None;
            let mut role = PeerRole::Control;
            let mut ttl_secs = None;
            let mut index = 0;
            while index < args.len() {
                if let Some(value) = take_flag(args, &mut index, "--label")? {
                    label = Some(value);
                    continue;
                }
                if let Some(value) = take_flag(args, &mut index, "--role")? {
                    role = PeerRole::parse(&value).ok_or_else(|| {
                        i18n::t_args(
                            "Unknown pairing role {role}; expected control or view",
                            &[("role", value.clone())],
                        )
                    })?;
                    continue;
                }
                if let Some(value) = take_flag(args, &mut index, "--ttl-secs")? {
                    ttl_secs = Some(value.parse::<u64>().map_err(|error| {
                        i18n::t_args(
                            "Invalid pairing TTL {value}: {error}",
                            &[("value", value.clone()), ("error", error.to_string())],
                        )
                    })?);
                    continue;
                }
                return Err(unexpected(args, index));
            }
            Ok(AttachArgs::Invite {
                label,
                role,
                ttl_secs,
            })
        }
        "devices" => Ok(AttachArgs::Devices {
            server: only_server(args)?,
        }),
        "sessions" => Ok(AttachArgs::Sessions {
            server: only_server(args)?,
        }),
        "bootstrap" => Ok(AttachArgs::Bootstrap {
            server: only_server(args)?,
        }),
        "pairings" => Ok(AttachArgs::Pairings {
            server: only_server(args)?,
        }),
        "revoke" => {
            let (device_id, server) = positional_and_server(args, "device id")?;
            Ok(AttachArgs::Revoke { device_id, server })
        }
        "cancel-pairing" => {
            let (pairing_id, server) = positional_and_server(args, "pairing id")?;
            Ok(AttachArgs::CancelPairing { pairing_id, server })
        }
        "show" => {
            let (session_id, server) = positional_and_server(args, "session id")?;
            Ok(AttachArgs::Show { session_id, server })
        }
        "cancel" => {
            let (run_id, server) = positional_and_server(args, "run id")?;
            Ok(AttachArgs::Cancel { run_id, server })
        }
        "create" => {
            let mut title = None;
            let mut server = None;
            let mut index = 0;
            while index < args.len() {
                if let Some(value) = take_flag(args, &mut index, "--title")? {
                    title = Some(value);
                    continue;
                }
                if let Some(value) = take_flag(args, &mut index, "--server")? {
                    server = Some(value);
                    continue;
                }
                return Err(unexpected(args, index));
            }
            Ok(AttachArgs::Create { title, server })
        }
        "send" => {
            let mut session_id = None;
            let mut message = None;
            let mut provider = None;
            let mut model = None;
            let mut thinking = None;
            let mut server = None;
            let mut index = 0;
            while index < args.len() {
                if let Some(value) = take_flag(args, &mut index, "--message")? {
                    message = Some(value);
                    continue;
                }
                if let Some(value) = take_flag(args, &mut index, "--provider")? {
                    provider = Some(value);
                    continue;
                }
                if let Some(value) = take_flag(args, &mut index, "--model")? {
                    model = Some(value);
                    continue;
                }
                if let Some(value) = take_flag(args, &mut index, "--thinking")? {
                    thinking = Some(value);
                    continue;
                }
                if let Some(value) = take_flag(args, &mut index, "--server")? {
                    server = Some(value);
                    continue;
                }
                if !args[index].starts_with('-') && session_id.is_none() {
                    session_id = Some(args[index].clone());
                    index += 1;
                    continue;
                }
                return Err(unexpected(args, index));
            }
            Ok(AttachArgs::Send {
                session_id: session_id.ok_or_else(|| i18n::t("Missing session id"))?,
                message: message.ok_or_else(|| i18n::t("Missing --message"))?,
                provider,
                model,
                thinking,
                server,
            })
        }
        "approve" => {
            let mut approval_id = None;
            let mut approved = None;
            let mut note = None;
            let mut server = None;
            let mut index = 0;
            while index < args.len() {
                if args[index] == "--allow" {
                    approved = Some(true);
                    index += 1;
                    continue;
                }
                if args[index] == "--deny" {
                    approved = Some(false);
                    index += 1;
                    continue;
                }
                if let Some(value) = take_flag(args, &mut index, "--note")? {
                    note = Some(value);
                    continue;
                }
                if let Some(value) = take_flag(args, &mut index, "--server")? {
                    server = Some(value);
                    continue;
                }
                if !args[index].starts_with('-') && approval_id.is_none() {
                    approval_id = Some(args[index].clone());
                    index += 1;
                    continue;
                }
                return Err(unexpected(args, index));
            }
            Ok(AttachArgs::Approve {
                approval_id: approval_id.ok_or_else(|| i18n::t("Missing approval id"))?,
                approved: approved.ok_or_else(|| i18n::t("Choose --allow or --deny"))?,
                note,
                server,
            })
        }
        "watch" => {
            let mut session_id = None;
            let mut cursor = 0u64;
            let mut once = false;
            let mut server = None;
            let mut index = 0;
            while index < args.len() {
                if let Some(value) = take_flag(args, &mut index, "--cursor")? {
                    cursor = value.parse::<u64>().map_err(|error| {
                        i18n::t_args(
                            "Invalid cursor {value}: {error}",
                            &[("value", value.clone()), ("error", error.to_string())],
                        )
                    })?;
                    continue;
                }
                if args[index] == "--once" {
                    once = true;
                    index += 1;
                    continue;
                }
                if let Some(value) = take_flag(args, &mut index, "--server")? {
                    server = Some(value);
                    continue;
                }
                if !args[index].starts_with('-') && session_id.is_none() {
                    session_id = Some(args[index].clone());
                    index += 1;
                    continue;
                }
                return Err(unexpected(args, index));
            }
            Ok(AttachArgs::Watch {
                session_id: session_id.ok_or_else(|| i18n::t("Missing session id"))?,
                cursor,
                once,
                server,
            })
        }
        other => Err(i18n::t_args(
            "Unknown attach subcommand: {command}",
            &[("command", other.to_string())],
        )),
    }
}

fn unexpected(args: &[String], index: usize) -> String {
    i18n::t_args(
        "Unexpected argument: {argument}",
        &[("argument", args[index].clone())],
    )
}

fn no_arguments(args: &[String]) -> Result<(), String> {
    if let Some(argument) = args.first() {
        return Err(i18n::t_args(
            "Unexpected argument: {argument}",
            &[("argument", argument.clone())],
        ));
    }
    Ok(())
}

fn only_server(args: &[String]) -> Result<Option<String>, String> {
    let mut server = None;
    let mut index = 0;
    while index < args.len() {
        if let Some(value) = take_flag(args, &mut index, "--server")? {
            server = Some(value);
            continue;
        }
        return Err(unexpected(args, index));
    }
    Ok(server)
}

fn positional_and_server(args: &[String], what: &str) -> Result<(String, Option<String>), String> {
    let mut positional = None;
    let mut server = None;
    let mut index = 0;
    while index < args.len() {
        if let Some(value) = take_flag(args, &mut index, "--server")? {
            server = Some(value);
            continue;
        }
        if !args[index].starts_with('-') && positional.is_none() {
            positional = Some(args[index].clone());
            index += 1;
            continue;
        }
        return Err(unexpected(args, index));
    }
    let positional =
        positional.ok_or_else(|| i18n::t_args("Missing {what}", &[("what", what.to_string())]))?;
    Ok((positional, server))
}
