---
name: agr
description: Tag this agent session or find past sessions in the agr registry. Use to record what a session is working on, or to look up a session to resume.
---

# agr

`agr` keeps one row per agent session in a local SQLite registry.
The plugin registers this session on startup and exports its ID as `AGR_SESSION_ID`.

## Tag this session

Pipe one JSON Patch array to `agr update`:

```sh
echo '[{"op":"add","path":"/metadata/task","value":"fix login"}]' | agr update
```

- A patch can change `/status` (`active` or `inactive`) and `/metadata` (any JSON object).
- If one operation fails, nothing is saved.
- To change another session, pass its ID: `agr update SESSION_ID`.
- If `AGR_SESSION_ID` is empty, registration failed. Report it rather than guess an ID.

## Find sessions

`agr query` runs one read-only SQL statement and prints the rows as JSON:

```sh
agr query "SELECT session_id, cwd FROM sessions WHERE json_extract(metadata, '$.task') = 'fix login'"
```

The `sessions` table has these columns:

| Column       | Value                                         |
| ------------ | --------------------------------------------- |
| `session_id` | Native session ID                             |
| `harness`    | `claude` or `pi`                              |
| `cwd`        | Directory the session started in              |
| `status`     | `active` or `inactive`; a label, not liveness |
| `metadata`   | JSON text                                     |
| `created_at` | Registration time, UTC                        |
| `updated_at` | Last change, UTC                              |

Resume a session from its `cwd` with `claude --resume SESSION_ID` or `pi --session SESSION_ID`.
