use std::{fs, path::Path, time::Duration};

use anyhow::{Context, Result, bail};
use json_patch::{Patch, PatchOperation};
use rusqlite::{
    Connection, OptionalExtension, TransactionBehavior,
    hooks::{AuthAction, AuthContext, Authorization},
    types::ValueRef,
};
use serde::Serialize;
use serde_json::{Map, Number, Value, json};

#[derive(Serialize)]
pub(super) struct Record {
    pub key: String,
    pub value: Value,
}

pub(super) fn open(path: &Path) -> Result<Connection> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).context("create database directory")?;
    }
    let connection = Connection::open(path).context("open registry database")?;
    connection.busy_timeout(Duration::from_secs(5))?;
    connection
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS sessions (
                session_id TEXT PRIMARY KEY NOT NULL,
                harness TEXT NOT NULL,
                cwd TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'inactive')),
                metadata TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(metadata) AND json_type(metadata) = 'object'),
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            ) STRICT;",
        )
        .context("initialize sessions table")?;
    Ok(connection)
}

pub(super) fn register(
    connection: &Connection,
    session_id: &str,
    harness: &str,
    cwd: &str,
) -> Result<()> {
    connection
        .execute(
            "INSERT INTO sessions (session_id, harness, cwd, created_at, updated_at)
             VALUES (?1, ?2, ?3, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
             ON CONFLICT(session_id) DO NOTHING",
            (session_id, harness, cwd),
        )
        .context("register session")?;
    Ok(())
}

pub(super) fn update(connection: &mut Connection, session_id: &str, patch: &Patch) -> Result<()> {
    let allowed = |path: &str| match path.strip_prefix('/') {
        None => path.is_empty(),
        Some(path) => matches!(path.split('/').next(), Some("status" | "metadata")),
    };
    for operation in &patch.0 {
        let from = match operation {
            PatchOperation::Move(operation) => Some(operation.from.as_str()),
            PatchOperation::Copy(operation) => Some(operation.from.as_str()),
            _ => None,
        };
        if !allowed(operation.path().as_str()) || from.is_some_and(|path| !allowed(path)) {
            bail!("patch paths may reference only status and metadata");
        }
    }

    // Reserve the writer before reading so concurrent patches see committed edits.
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (status, metadata) = session_state(&transaction, session_id)?;
    let original = json!({"status": status, "metadata": metadata});
    let mut document = original.clone();
    json_patch::patch(&mut document, patch).context("apply JSON Patch")?;

    let field_count = document.as_object().map(Map::len);
    let (Some(status @ ("active" | "inactive")), Some(metadata), Some(2)) = (
        document["status"].as_str(),
        document["metadata"].as_object(),
        field_count,
    ) else {
        bail!("patch result must contain only status (active or inactive) and metadata (object)");
    };
    if document != original {
        write_session(&transaction, session_id, status, metadata)?;
    }
    transaction.commit()?;
    Ok(())
}

pub(super) fn record(
    connection: &mut Connection,
    session_id: &str,
    candidates: Vec<Record>,
) -> Result<Vec<Record>> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (status, mut metadata) = session_state(&transaction, session_id)?;
    let mut changes = Vec::new();
    for entry in candidates {
        let values = metadata
            .entry(entry.key.clone())
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .with_context(|| format!("metadata key {:?} is not a list", entry.key))?;
        if !values.contains(&entry.value) {
            values.push(entry.value.clone());
            changes.push(entry);
        }
    }
    if !changes.is_empty() {
        write_session(&transaction, session_id, &status, &metadata)?;
    }
    transaction.commit()?;
    Ok(changes)
}

fn session_state(
    connection: &Connection,
    session_id: &str,
) -> Result<(String, Map<String, Value>)> {
    let (status, metadata): (String, String) = connection
        .query_row(
            "SELECT status, metadata FROM sessions WHERE session_id = ?1",
            [session_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .context("session not found")?;
    Ok((status, serde_json::from_str(&metadata)?))
}

fn write_session(
    connection: &Connection,
    session_id: &str,
    status: &str,
    metadata: &Map<String, Value>,
) -> Result<()> {
    connection.execute(
        "UPDATE sessions SET status = ?2, metadata = ?3,
         updated_at = max(strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
                          strftime('%Y-%m-%dT%H:%M:%fZ', updated_at, '+0.001 seconds'))
         WHERE session_id = ?1",
        (session_id, status, serde_json::to_string(metadata)?),
    )?;
    Ok(())
}

pub(super) fn query(connection: &Connection, sql: &str) -> Result<Vec<Value>> {
    connection.pragma_update(None, "query_only", true)?;
    // SQLite classifies ATTACH and transaction control as read-only.
    connection.authorizer(Some(|context: AuthContext<'_>| match context.action {
        AuthAction::Attach { .. }
        | AuthAction::Detach { .. }
        | AuthAction::Transaction { .. }
        | AuthAction::Savepoint { .. }
        | AuthAction::Pragma {
            pragma_value: Some(_),
            ..
        } => Authorization::Deny,
        _ => Authorization::Allow,
    }))?;
    let mut statement = connection.prepare(sql).context("prepare query")?;
    if !statement.readonly() || statement.column_count() == 0 {
        bail!("query requires one read-only statement returning columns");
    }

    let names = statement
        .column_names()
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut rows = statement.query([])?;
    let mut output = Vec::new();
    while let Some(row) = rows.next()? {
        let mut object = Map::new();
        for (index, name) in names.iter().enumerate() {
            let value = match row.get_ref(index)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(value) => Value::from(value),
                ValueRef::Real(value) => Value::Number(
                    Number::from_f64(value).context("query returned a non-finite number")?,
                ),
                ValueRef::Text(value) => Value::from(std::str::from_utf8(value)?),
                ValueRef::Blob(value) => serde_json::to_value(value)?,
            };
            object.insert(name.clone(), value);
        }
        output.push(Value::Object(object));
    }
    Ok(output)
}
