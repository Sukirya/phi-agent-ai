//! `connectors` command parsing.

use std::collections::BTreeMap;

use phi_contracts::plugin::ConnectorCompleteInput;
use phi_i18n as i18n;

use super::Command;
use super::common::{parse_id, take_flag};

pub(super) fn parse_connectors(rest: &[String]) -> Result<Command, String> {
    let sub = rest
        .first()
        .map(String::as_str)
        .ok_or_else(|| i18n::t("connectors requires a subcommand"))?;
    let args = &rest[1..];
    match sub {
        "list" => Ok(Command::ConnectorsList),
        "begin" => {
            let plugin_id = args
                .first()
                .ok_or_else(|| i18n::t("connectors begin requires a plugin id"))?
                .clone();
            let connector_id = args
                .get(1)
                .ok_or_else(|| i18n::t("connectors begin requires a connector id"))?
                .clone();
            let mut label = None;
            let mut index = 2;
            while index < args.len() {
                if let Some(value) = take_flag(args, &mut index, "--label")? {
                    label = Some(value);
                } else {
                    return Err(i18n::t_args(
                        "Unknown connectors argument: {arg}",
                        &[("arg", args[index].clone())],
                    ));
                }
            }
            Ok(Command::ConnectorsBegin {
                plugin_id,
                connector_id,
                label,
            })
        }
        "complete" => {
            let plugin_id = args
                .first()
                .ok_or_else(|| i18n::t("connectors complete requires a plugin id"))?
                .clone();
            let connector_id = args
                .get(1)
                .ok_or_else(|| i18n::t("connectors complete requires a connector id"))?
                .clone();
            let mut attempt_id = None;
            let mut code = None;
            let mut label = None;
            let mut fields = BTreeMap::new();
            let mut index = 2;
            while index < args.len() {
                if let Some(value) = take_flag(args, &mut index, "--attempt")? {
                    attempt_id = Some(value);
                } else if let Some(value) = take_flag(args, &mut index, "--code")? {
                    code = Some(value);
                } else if let Some(value) = take_flag(args, &mut index, "--label")? {
                    label = Some(value);
                } else if let Some(value) = take_flag(args, &mut index, "--field")? {
                    let (key, value) = value
                        .split_once('=')
                        .ok_or_else(|| i18n::t("--field expects key=value"))?;
                    fields.insert(key.to_string(), value.to_string());
                } else {
                    return Err(i18n::t_args(
                        "Unknown connectors argument: {arg}",
                        &[("arg", args[index].clone())],
                    ));
                }
            }
            let attempt_id =
                attempt_id.ok_or_else(|| i18n::t("connectors complete requires --attempt"))?;
            Ok(Command::ConnectorsComplete(ConnectorCompleteInput {
                plugin_id,
                connector_id,
                attempt_id,
                code,
                fields,
                label,
            }))
        }
        "status" => Ok(Command::ConnectorsStatus(parse_id(args, 0)?)),
        "disconnect" => {
            let plugin_id = args
                .first()
                .ok_or_else(|| i18n::t("connectors disconnect requires a plugin id"))?
                .clone();
            let connection_id = args
                .get(1)
                .ok_or_else(|| i18n::t("connectors disconnect requires a connection id"))?
                .clone();
            Ok(Command::ConnectorsDisconnect {
                plugin_id,
                connection_id,
            })
        }
        "test" => {
            let plugin_id = args
                .first()
                .ok_or_else(|| i18n::t("connectors test requires a plugin id"))?
                .clone();
            let connector_id = args
                .get(1)
                .ok_or_else(|| i18n::t("connectors test requires a connector id"))?
                .clone();
            let connection_id = args
                .get(2)
                .ok_or_else(|| i18n::t("connectors test requires a connection id"))?
                .clone();
            Ok(Command::ConnectorsTest {
                plugin_id,
                connector_id,
                connection_id,
            })
        }
        other => Err(i18n::t_args(
            "Unknown connectors subcommand: {command}",
            &[("command", other.to_string())],
        )),
    }
}
