pub(crate) fn print_help() {
    eprintln!(
        r#"phi-headless — local-first agent node without a UI

Usage:
  phi-headless [global options] <command> [options]

Commands:
  run --message TEXT [--session ID] [--provider ID]
      [--model ID] [--thinking off|low|medium|high|xhigh|max]
      [--approval deny|allow|prompt] [--no-stream] [--title TEXT]
  serve [--listen ADDR] [--lan] [--public-addr HOST[:PORT]]...
      [--pairing-label NAME] [--pairing-role control|view] [--pairing-ttl-secs N]
  attach pair (--link LINK | LINK) [--name NAME]  attach servers
  attach invite [--label NAME] [--role control|view] [--ttl-secs N]
  attach devices [--server NAME]
  attach revoke <device-id> [--server NAME]
  attach pairings [--server NAME]
  attach cancel-pairing <pairing-id> [--server NAME]
  attach bootstrap [--server NAME]
  attach sessions [--server NAME]
  attach show <session-id> [--server NAME]
  attach create [--title TEXT] [--server NAME]
  attach send <session-id> --message TEXT [--provider ID] [--model ID]
      [--thinking LEVEL] [--server NAME]
  attach approve <id> --allow|--deny [--note TEXT] [--server NAME]
  attach cancel <run-id> [--server NAME]
  attach watch <session-id> [--cursor N] [--once] [--server NAME]
  sessions list
  sessions show <id>
  sessions delete <id>
  agents list <session-id>
  agents show <agent-id>
  image configure [--provider-id ID] --model MODEL
      [--size S] [--quality Q] [--format F]
      [--max-per-turn N] [--max-bytes N] [--grant-egress] [--disabled]
  image show
  image generate --prompt TEXT [--session ID] [--size S] [--count N] [--out PATH]
  image list [--session ID]
  image delete <asset-id>
  decision configure [--provider-id ID] --model MODEL
      [--timeout-ms N] [--triage] [--triage-threshold F] [--triage-tool TOOL]...
      [--compaction] [--compaction-threshold F] [--compaction-min-chars N]
      [--grant-egress] [--disabled]
  decision show
  decision test --state TEXT
  web status
  web configure [--search-provider tavily|searxng] [--search-endpoint URL]
      [--search-key env:NAME|literal:VALUE|VALUE] [--clear-search-key]
      [--search-max-results N] [--search-max-per-turn N]
      [--grant-search-egress|--deny-search-egress]
      [--enable-search|--disable-search]
      [--grant-fetch-egress|--deny-fetch-egress]
      [--enable-fetch|--disable-fetch]
      [--fetch-max-bytes N] [--fetch-timeout-secs N] [--fetch-max-chars N]
      [--fetch-max-per-turn N]
  web search QUERY [--max-results N]
  web fetch URL [--start-index N] [--max-chars N]
  roles list
  roles set <role> --model MODEL [--provider ID] [--thinking LEVEL] [--grant-egress]
  roles clear <role>
  approve <id> --allow|--deny [--note TEXT]
  cancel <run-id>
  status <run-id>
  bootstrap
  providers [--gateway main|image|decision] list
  providers [--gateway ...] show <id>
  providers [--gateway ...] add --name NAME --protocol P --base-url URL --model MODEL
      [--api-key env:NAME|literal:VALUE|VALUE] [--auth x_api_key|bearer|none]
      [--max-output-tokens N]
      [--temperature N] [--models a,b] [--model-map role=model]
      [--icon NAME] [--icon-color #hex] [--website URL] [--notes TEXT]
      [--sort-index N] [--activate] [--disabled]
  providers [--gateway ...] update <id> [same flags]
  providers [--gateway ...] remove <id>
  providers [--gateway ...] use <id>
  providers [--gateway ...] test [id]
  providers [--gateway ...] models [id]
  memory list [--text TEXT] [--scope user|project|agent|run] [--state STATE]
      [--project ID] [--run ID] [--limit N] [--offset N]
  memory search QUERY [--scope SCOPE] [--limit N] [--min-score N]
      [--include-inactive]
  memory show <id>
  memory add --fact TEXT [--scope user|project|agent]
      [--source user|system|tool|model|external] [--confidence N]
      [--valid-from RFC3339] [--valid-to RFC3339] [--episode TEXT]
      [--episode-source SOURCE] [--episode-label TEXT] [--reason TEXT]
  memory invalidate <id> --reason TEXT
  memory correct <id> --fact TEXT --reason TEXT
  memory supersede <id> --fact TEXT --scope user|project|agent --reason TEXT
      [--source TRUST] [--confidence N] [--valid-from T] [--valid-to T]
  memory forget <id>... | --id ID | --scope SCOPE | --project ID | --run ID | --all
      [--reason TEXT]
  memory maintain [--project ID] [--dry-run|--apply]
  memory dream [--project ID] [--instructions TEXT] [--max-transcripts N]
      [--dry-run|--apply] | --status
  memory stats
  plugins list
  plugins show <plugin-id>
  plugins enable|disable <plugin-id>
  plugins trust|untrust <plugin-id>
  plugins install <directory>
  plugins uninstall <plugin-id>
  connectors list
  connectors begin <plugin-id> <connector-id> [--label TEXT]
  connectors complete <plugin-id> <connector-id> --attempt ID
      [--code CODE] [--field key=value]... [--label TEXT]
  connectors status <attempt-id>
  connectors disconnect <plugin-id> <connection-id>
  connectors test <plugin-id> <connector-id> <connection-id>

Global options:
  --data-dir DIR    default $PHI_DATA_DIR or ./.phi
  --workspace DIR   default $PHI_WORKSPACE or <data-dir>/workspace
  --lang LANG       en or zh-CN (default $PHI_LANG, then saved setting)
  --quiet           suppress per-event JSON lines on stdout
  --json            accepted; stdout is already JSONL

attach: --data-dir is this client's identity and pin store. `attach invite`
runs on the server machine and reads --data-dir as the running node's data
directory. `pair --name` labels the server in this client's list; the device
name shown on the server comes from the invite label or the host name.
Every attach connection is TLS with a pinned node certificate.

stdout: one JSON object per line (events, model deltas, final result)
stderr: logs and human summaries
exit:   0 success, 3 aborted, 4 failed, 5 needs reconciliation, 2 usage/config error"#
    );
}
