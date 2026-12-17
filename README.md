<div align="center">

# agr

Find your agent sessions after the terminal closes.

[![CI](https://github.com/hschne/agent-registry/actions/workflows/check.yml/badge.svg)](https://github.com/hschne/agent-registry/actions/workflows/check.yml)
[![Release](https://img.shields.io/github/v/release/hschne/agent-registry)](https://github.com/hschne/agent-registry/releases/latest)
[![License](https://img.shields.io/github/license/hschne/agent-registry)](LICENSE)

</div>

## What's this?

`agr` keeps a list of your agent sessions in a local SQLite database. Tag a session, find it later with SQL, and resume it.

## Install

Download `agr` for Linux or macOS from [Releases](https://github.com/hschne/agent-registry/releases) and put it on your `PATH`. Or build it with `cargo install --path . --locked`.

Then add the plugin to your agent. It registers each session on start and adds an `agr` skill:

```sh
# Claude Code
claude plugin marketplace add hschne/agent-registry
claude plugin install agr@agent-registry

# Pi
pi install git:github.com/hschne/agent-registry
```

## Usage

Inside an agent, `agr update` changes the current session. It reads a [JSON Patch](https://datatracker.ietf.org/doc/html/rfc6902) for `status` and `metadata`:

```sh
echo '[{"op":"add","path":"/metadata/task","value":"review"}]' | agr update
```

Find sessions with SQL, then resume one with `claude --resume ID` or `pi --session ID`:

```sh
agr query "SELECT session_id, cwd FROM sessions WHERE json_extract(metadata, '$.task') = 'review'"
```

The `sessions` table has `session_id`, `harness`, `cwd`, `status`, `metadata`, `created_at` and `updated_at`. The database is in `~/.local/share/agr/registry.db`.

## Record tool results

Install `jq` and add a rule to `~/.config/agr/rules.toml` (respects `XDG_CONFIG_HOME`):

```toml
[[observe]]
tool = "mcp__linear__save_issue"
record.linear_issues = 'select(.input | has("id") | not) | .result.url // empty'
```

`record.<key>` runs a jq filter over `{tool, input, result}` and adds new values to that key’s list. For Bash, use `tool = "bash"` and optionally a command prefix such as `command = "gh pr create"`.

Preview with `agr observe --dry-run < tool-call.json`.

## Development

```sh
mise install     # Tools and pre-commit hook
mise run check   # Format, lint, hook syntax
```

Push a `vX.Y.Z` tag that matches `Cargo.toml` to publish a release.

## License

[MIT](LICENSE) © Hans Schnedlitz
