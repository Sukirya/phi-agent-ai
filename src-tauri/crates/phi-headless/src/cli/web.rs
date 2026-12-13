use phi_i18n as i18n;

use super::Command;
use super::common::take_flag;

pub(crate) struct WebConfigPatch {
    pub(crate) search_enabled: Option<bool>,
    pub(crate) search_provider: Option<String>,
    pub(crate) search_endpoint: Option<String>,
    pub(crate) search_api_key: Option<String>,
    pub(crate) clear_search_api_key: bool,
    pub(crate) search_max_results: Option<u32>,
    pub(crate) search_max_per_turn: Option<u32>,
    pub(crate) search_egress: Option<bool>,
    pub(crate) fetch_enabled: Option<bool>,
    pub(crate) fetch_egress: Option<bool>,
    pub(crate) fetch_max_bytes: Option<u64>,
    pub(crate) fetch_timeout_secs: Option<u64>,
    pub(crate) fetch_max_chars: Option<usize>,
    pub(crate) fetch_max_per_turn: Option<u32>,
}

impl WebConfigPatch {
    fn empty() -> Self {
        Self {
            search_enabled: None,
            search_provider: None,
            search_endpoint: None,
            search_api_key: None,
            clear_search_api_key: false,
            search_max_results: None,
            search_max_per_turn: None,
            search_egress: None,
            fetch_enabled: None,
            fetch_egress: None,
            fetch_max_bytes: None,
            fetch_timeout_secs: None,
            fetch_max_chars: None,
            fetch_max_per_turn: None,
        }
    }
}

pub(super) fn parse_web(rest: &[String]) -> Result<Command, String> {
    let Some(sub) = rest.first().map(String::as_str) else {
        return Err(i18n::t(
            "web requires a subcommand: status, configure, search or fetch",
        ));
    };
    let args = &rest[1..];
    match sub {
        "status" => Ok(Command::WebStatus),
        "configure" => parse_configure(args),
        "search" => parse_search(args),
        "fetch" => parse_fetch(args),
        other => Err(i18n::t_args(
            "Unknown web subcommand: {command}",
            &[("command", other.to_string())],
        )),
    }
}

fn parse_configure(args: &[String]) -> Result<Command, String> {
    let mut patch = WebConfigPatch::empty();
    let mut index = 0;
    while index < args.len() {
        if let Some(value) = take_flag(args, &mut index, "--search-provider")? {
            patch.search_provider = Some(value);
        } else if let Some(value) = take_flag(args, &mut index, "--search-endpoint")? {
            patch.search_endpoint = Some(value);
        } else if let Some(value) = take_flag(args, &mut index, "--search-key")? {
            patch.search_api_key = Some(value);
        } else if let Some(value) = take_flag(args, &mut index, "--search-max-results")? {
            patch.search_max_results = Some(parse_number("--search-max-results", &value)?);
        } else if let Some(value) = take_flag(args, &mut index, "--search-max-per-turn")? {
            patch.search_max_per_turn = Some(parse_number("--search-max-per-turn", &value)?);
        } else if let Some(value) = take_flag(args, &mut index, "--fetch-max-bytes")? {
            patch.fetch_max_bytes = Some(parse_number("--fetch-max-bytes", &value)?);
        } else if let Some(value) = take_flag(args, &mut index, "--fetch-timeout-secs")? {
            patch.fetch_timeout_secs = Some(parse_number("--fetch-timeout-secs", &value)?);
        } else if let Some(value) = take_flag(args, &mut index, "--fetch-max-chars")? {
            patch.fetch_max_chars = Some(parse_number("--fetch-max-chars", &value)?);
        } else if let Some(value) = take_flag(args, &mut index, "--fetch-max-per-turn")? {
            patch.fetch_max_per_turn = Some(parse_number("--fetch-max-per-turn", &value)?);
        } else if args[index] == "--clear-search-key" {
            patch.clear_search_api_key = true;
            index += 1;
        } else if args[index] == "--grant-search-egress" {
            patch.search_egress = Some(true);
            index += 1;
        } else if args[index] == "--deny-search-egress" {
            patch.search_egress = Some(false);
            index += 1;
        } else if args[index] == "--grant-fetch-egress" {
            patch.fetch_egress = Some(true);
            index += 1;
        } else if args[index] == "--deny-fetch-egress" {
            patch.fetch_egress = Some(false);
            index += 1;
        } else if args[index] == "--enable-search" {
            patch.search_enabled = Some(true);
            index += 1;
        } else if args[index] == "--disable-search" {
            patch.search_enabled = Some(false);
            index += 1;
        } else if args[index] == "--enable-fetch" {
            patch.fetch_enabled = Some(true);
            index += 1;
        } else if args[index] == "--disable-fetch" {
            patch.fetch_enabled = Some(false);
            index += 1;
        } else {
            return Err(unknown(&args[index]));
        }
    }
    Ok(Command::WebConfigure(patch))
}

fn parse_search(args: &[String]) -> Result<Command, String> {
    let Some(query) = args.first().filter(|value| !value.starts_with('-')) else {
        return Err(i18n::t("web search requires a query"));
    };
    let mut max_results = None;
    let mut index = 1;
    while index < args.len() {
        if let Some(value) = take_flag(args, &mut index, "--max-results")? {
            max_results = Some(parse_number("--max-results", &value)?);
        } else {
            return Err(unknown(&args[index]));
        }
    }
    Ok(Command::WebSearch {
        query: query.clone(),
        max_results,
    })
}

fn parse_fetch(args: &[String]) -> Result<Command, String> {
    let Some(url) = args.first().filter(|value| !value.starts_with('-')) else {
        return Err(i18n::t("web fetch requires a URL"));
    };
    let mut start_index = None;
    let mut max_chars = None;
    let mut index = 1;
    while index < args.len() {
        if let Some(value) = take_flag(args, &mut index, "--start-index")? {
            start_index = Some(parse_number("--start-index", &value)?);
        } else if let Some(value) = take_flag(args, &mut index, "--max-chars")? {
            max_chars = Some(parse_number("--max-chars", &value)?);
        } else {
            return Err(unknown(&args[index]));
        }
    }
    Ok(Command::WebFetch {
        url: url.clone(),
        start_index,
        max_chars,
    })
}

fn parse_number<T: std::str::FromStr>(flag: &str, value: &str) -> Result<T, String> {
    value.parse().map_err(|_| {
        i18n::t_args(
            "Invalid number for {flag}: {value}",
            &[("flag", flag.to_string()), ("value", value.to_string())],
        )
    })
}

fn unknown(arg: &str) -> String {
    i18n::t_args("Unknown argument: {arg}", &[("arg", arg.to_string())])
}
