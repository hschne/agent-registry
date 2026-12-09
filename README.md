<div align="center">

# agr

Find your agent sessions after the terminal closes.

[![CI](https://github.com/hschne/agent-registry/actions/workflows/check.yml/badge.svg)](https://github.com/hschne/agent-registry/actions/workflows/check.yml)
[![Release](https://img.shields.io/github/v/release/hschne/agent-registry)](https://github.com/hschne/agent-registry/releases/latest)
[![License](https://img.shields.io/github/license/hschne/agent-registry)](LICENSE)

</div>

## What's this?

`agr` is a local SQLite registry for agent sessions. Save a native session ID, tag it with whatever matters to you, and find it later with SQL. Resume it in the agent you started it in. `agr` doesn't run agents or store their transcripts.

## Install

Grab an archive from [GitHub Releases](https://github.com/hschne/agent-registry/releases) for Linux or macOS (`x86_64` or `aarch64`). Extract it and put `agr` on your `PATH`:

```sh
mkdir -p ~/.local/bin
install -m 755 agr ~/.local/bin/agr
agr --version
```

SQLite is bundled. You don't need Node.js unless you use the Claude Code plugin.

### Build from source

With [Rust](https://rustup.rs/) and a C compiler, run this from the checkout:

```sh
cargo install --path . --locked
```

## Usage

With the [agent integration](#agent-integration), update your current session without looking up its ID:

```sh
printf '%s' '[{"op":"add","path":"/metadata/role","value":"review"}]' | agr update
```

To target another session or run outside an agent, pass its native ID to `agr update SESSION_ID`.

```sh
agr register SESSION_ID --harness pi --cwd "$PWD"
agr query "SELECT session_id, cwd FROM sessions WHERE harness = 'pi' AND json_extract(metadata, '$.role') = 'review'"
```

Use the native ID from your agent in place of `SESSION_ID`. Resume a session with `pi --session SESSION_ID` or `claude --resume SESSION_ID`.

- `register` requires an absolute working directory and leaves an existing session ID untouched, even if you call it with a different directory.
- `update` applies one [JSON Patch](https://datatracker.ietf.org/doc/html/rfc6902) array from stdin. It can change `status` and `metadata` only. If any operation fails, nothing is saved.
- `query` runs one read-only SQLite statement and returns a JSON array of rows. Use distinct column names or aliases as keys. `metadata` is JSON text; use SQLite functions such as `json_extract` to query it.

### Database

The database lives at `$XDG_DATA_HOME/agr/registry.db`, or `~/.local/share/agr/registry.db` if `XDG_DATA_HOME` isn't absolute. Use `--db PATH` to select another database.

| `sessions` column | Meaning                                                    |
| ----------------- | ---------------------------------------------------------- |
| `session_id`      | Native session ID, unique across harnesses                 |
| `harness`         | Agent name, such as `pi` or `claude`                       |
| `cwd`             | Absolute launch directory                                  |
| `status`          | `active` by default, or `inactive`. Not a liveness signal. |
| `metadata`        | JSON object as text, initially `{}`                        |
| `created_at`      | Registration time, in UTC                                  |
| `updated_at`      | Time of the last data change, in UTC                       |

## Agent integration

The `agr` plugin registers each [Claude Code](https://code.claude.com/) or [Pi](https://pi.dev) session on startup and resume, and exports its ID as `AGR_SESSION_ID` for shell commands. It also adds an `agr` skill, so the agent can tag its own session and find others. Sessions aren't marked inactive when you close the agent, and registration errors never block startup. The agent needs `agr` on its `PATH`.

Claude Code:

```sh
claude plugin marketplace add hschne/agent-registry
claude plugin install agr@agent-registry
```

Pi:

```sh
pi install git:github.com/hschne/agent-registry
```

With [Skillshare](https://github.com/runkids/skillshare), install both at once:

```sh
skillshare plugin add https://github.com/hschne/agent-registry --target claude --target pi -g
```

## Development

```sh
mise trust
mise install       # Install the pinned tools and wire up the pre-commit hook
mise run build     # Build target/debug/agr
mise run check     # Rust formatting, Clippy, and hook syntax
```

The CLI lives in [`src/`](src/), the startup hooks in [`hooks/`](hooks/), and the skill in [`skills/agr/`](skills/agr/). Issues and pull requests welcome.

## Releases

Keep the version in `Cargo.toml` and the `vX.Y.Z` tag in sync. Pushing a version tag runs CI and publishes the four platform archives and their SHA-256 checksums to GitHub Releases. Each archive contains `agr`.

## License

[MIT](LICENSE) © Hans Schnedlitz
