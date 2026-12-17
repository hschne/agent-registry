use std::{
    env, fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::registry::Record;

#[derive(Deserialize, Serialize)]
pub(super) struct ToolCall {
    tool: String,
    input: Map<String, Value>,
    result: Value,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rules {
    #[serde(default)]
    observe: Vec<Rule>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    tool: String,
    command: Option<String>,
    record: std::collections::BTreeMap<String, String>,
}

pub(super) fn records(call: &ToolCall, include_jq_errors: bool) -> Result<Vec<Record>> {
    let path = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .context("HOME is not set and XDG_CONFIG_HOME is not an absolute path")?
        .join("agr/rules.toml");
    let rules: Rules = match fs::read_to_string(&path) {
        Ok(contents) => {
            toml::from_str(&contents).with_context(|| format!("read {}", path.display()))?
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).with_context(|| format!("read {}", path.display())),
    };

    let mut records = Vec::new();
    for (index, rule) in rules.observe.into_iter().enumerate() {
        if rule.tool != call.tool {
            continue;
        }
        if let Some(prefix) = rule.command.as_deref()
            && !call
                .input
                .get("command")
                .and_then(Value::as_str)
                .is_some_and(|command| {
                    command
                        .trim_start()
                        .strip_prefix(prefix)
                        .is_some_and(|rest| {
                            rest.is_empty() || rest.starts_with(char::is_whitespace)
                        })
                })
        {
            continue;
        }
        for (key, filter) in rule.record {
            let values = evaluate(call, &filter, include_jq_errors)
                .with_context(|| format!("observe rule {}, record key {key:?}", index + 1))?;
            for value in values {
                if !value.is_null()
                    && !records
                        .iter()
                        .any(|entry: &Record| entry.key == key && entry.value == value)
                {
                    records.push(Record {
                        key: key.clone(),
                        value,
                    });
                }
            }
        }
    }
    Ok(records)
}

fn evaluate(call: &ToolCall, filter: &str, include_jq_errors: bool) -> Result<Vec<Value>> {
    let data = serde_json::to_vec(call)?;
    let mut child = Command::new("jq")
        .args(["-c", "--", filter])
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("start jq (required for observation rules)")?;
    let mut stdin = child.stdin.take().context("open jq stdin")?;
    let (written, output) = std::thread::scope(|scope| {
        let writer = scope.spawn(move || stdin.write_all(&data));
        let output = child.wait_with_output();
        (writer.join().expect("jq stdin writer panicked"), output)
    });
    let output = output.context("wait for jq")?;
    if !output.status.success() {
        if include_jq_errors {
            bail!(
                "jq failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        bail!(
            "jq failed ({}); use agr observe --dry-run to inspect the filter error",
            output.status
        );
    }
    written.context("send tool call to jq")?;
    serde_json::Deserializer::from_slice(&output.stdout)
        .into_iter()
        .collect::<serde_json::Result<_>>()
        .context("read jq output")
}
