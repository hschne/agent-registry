---
name: agr
description: Tag this agent session or find past sessions in the agr registry. Use to record what a session is working on, or to look up a session by harness, directory or metadata so it can be resumed.
---

# agr

`agr` keeps one row per agent session in a local SQLite registry. The startup hook registers this session and exports its native ID as `AGR_SESSION_ID`.

## Tag this session

Pipe one JSON Patch array to `agr update`. It changes `/status` (`active` or `inactive`) and `/metadata` (any JSON object) only, and saves nothing if one operation fails:

```sh
printf '%s\n' '[{"op":"add","path":"/metadata/task","value":"fix login"}]' | agr update
```

Pass a session ID to change another session: `agr update SESSION_ID`. When `AGR_SESSION_ID` is empty, the hook did not run: report that instead of guessing an ID.

## Find sessions

`agr query` runs one read-only SQLite statement and prints the rows as a JSON array:

```sh
agr query "SELECT session_id, harness, cwd FROM sessions WHERE json_extract(metadata, '$.task') = 'fix login'"
```

The `sessions` table has `session_id`, `harness` (`claude`, `pi`), `cwd`, `status`, `metadata` (JSON text), `created_at` and `updated_at`. `status` is a label, not proof the session is running. Resume a found session with `claude --resume SESSION_ID` or `pi --session SESSION_ID`, from its `cwd`.
