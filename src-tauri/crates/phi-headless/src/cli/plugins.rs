//! `plugins` command parsing.

use std::path::PathBuf;

use phi_i18n as i18n;

use super::Command;
use super::common::parse_id;

pub(super) fn parse_plugins(rest: &[String]) -> Result<Command, String> {
    let sub = rest
        .first()
        .map(String::as_str)
        .ok_or_else(|| i18n::t("plugins requires a subcommand"))?;
    let args = &rest[1..];
    match sub {
        "list" => Ok(Command::PluginsList),
        "show" => Ok(Command::PluginsShow(parse_id(args, 0)?)),
        "enable" => Ok(Command::PluginsSetEnabled {
            id: parse_id(args, 0)?,
            enabled: true,
        }),
        "disable" => Ok(Command::PluginsSetEnabled {
            id: parse_id(args, 0)?,
            enabled: false,
        }),
        "trust" => Ok(Command::PluginsSetTrusted {
            id: parse_id(args, 0)?,
            trusted: true,
        }),
        "untrust" => Ok(Command::PluginsSetTrusted {
            id: parse_id(args, 0)?,
            trusted: false,
        }),
        "install" => {
            let path = args
                .first()
                .ok_or_else(|| i18n::t("plugins install requires a directory"))?;
            Ok(Command::PluginsInstall(PathBuf::from(path)))
        }
        "uninstall" => Ok(Command::PluginsUninstall(parse_id(args, 0)?)),
        other => Err(i18n::t_args(
            "Unknown plugins subcommand: {command}",
            &[("command", other.to_string())],
        )),
    }
}
