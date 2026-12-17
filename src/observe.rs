use std::{env, fs, path::PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use jaq_core::{
    Compiler, Ctx, Vars, data,
    load::{Arena, File, Loader},
};
use jaq_json::Val;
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

fn evaluate(call: &ToolCall, code: &str, include_jq_errors: bool) -> Result<Vec<Value>> {
    let input: Val = serde_json::from_value(serde_json::to_value(call)?)?;
    let defs = jaq_core::defs()
        .chain(jaq_std::defs())
        .chain(jaq_json::defs());
    let arena = Arena::default();
    let modules = Loader::new(defs)
        .load(&arena, File { code, path: () })
        .map_err(|errors| anyhow!("invalid jq filter: {errors:?}"))?;
    let funs = jaq_core::funs()
        .chain(jaq_std::funs().filter(|(name, _, _)| *name != "env"))
        .chain(jaq_json::funs());
    let filter = Compiler::default()
        .with_funs(funs)
        .compile(modules)
        .map_err(|errors| anyhow!("invalid jq filter: {errors:?}"))?;
    let context = Ctx::<data::JustLut<Val>>::new(&filter.lut, Vars::new([]));
    filter
        .id
        .run((context, input))
        .map(|result| match result {
            Ok(value) => serde_json::from_str(&value.to_string()).context("read filter output"),
            Err(exception) if include_jq_errors => match exception.get_err() {
                Ok(error) => bail!("jq filter failed: {error}"),
                Err(_) => bail!("jq filter halted"),
            },
            Err(_) => bail!("jq filter failed; use agr observe --dry-run to inspect the error"),
        })
        .collect()
}
