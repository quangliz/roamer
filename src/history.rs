use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::context;
use crate::paths::RuntimePaths;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HistoryMessage {
    pub role: String,
    pub content: String,
}

pub fn load(paths: &RuntimePaths, max_messages: usize) -> Result<Vec<HistoryMessage>> {
    if !paths.history.exists() {
        return Ok(Vec::new());
    }
    let data =
        fs::read(&paths.history).with_context(|| format!("read {}", paths.history.display()))?;
    let value: Value = serde_json::from_slice(&data)
        .with_context(|| format!("parse {}", paths.history.display()))?;
    let Some(items) = value.as_array() else {
        return Ok(Vec::new());
    };
    let mut messages = Vec::new();
    let mut legacy_roles = false;
    for item in items {
        let Some(object) = item.as_object() else {
            continue;
        };
        if object.get("tool_calls").is_some() {
            continue;
        }
        let role = match object
            .get("role")
            .and_then(Value::as_str)
            .unwrap_or_default()
        {
            "human" => {
                legacy_roles = true;
                "user"
            }
            "ai" => {
                legacy_roles = true;
                "assistant"
            }
            "user" => "user",
            "assistant" => "assistant",
            _ => continue,
        };
        let content = content_to_text(object.get("content")).trim().to_string();
        if !content.is_empty() {
            messages.push(HistoryMessage {
                role: role.to_string(),
                content,
            });
        }
    }
    let start = messages.len().saturating_sub(max_messages.max(1));
    let messages = messages[start..].to_vec();
    if legacy_roles {
        write(paths, &messages)?;
    }
    Ok(messages)
}

pub fn save(
    paths: &RuntimePaths,
    messages: &[HistoryMessage],
    max_messages: usize,
    summary_max_entries: usize,
) -> Result<()> {
    let mut clean: Vec<_> = messages
        .iter()
        .filter(|message| {
            matches!(message.role.as_str(), "user" | "assistant")
                && !message.content.trim().is_empty()
        })
        .cloned()
        .collect();
    let max_messages = max_messages.max(1);
    if clean.len() > max_messages {
        let old = clean
            .drain(..clean.len() - max_messages)
            .collect::<Vec<_>>();
        let summaries = old.into_iter().map(|message| {
            let text: String = message.content.chars().take(180).collect();
            format!("{}: {}", message.role, text)
        });
        let _ = context::append_summary(paths, summaries, summary_max_entries)?;
    }
    write(paths, &clean)
}

pub fn clear(paths: &RuntimePaths) -> Result<usize> {
    let count = load(paths, usize::MAX)?.len();
    write(paths, &[])?;
    Ok(count)
}

fn write(paths: &RuntimePaths, messages: &[HistoryMessage]) -> Result<()> {
    paths.ensure_home()?;
    let tmp = paths
        .home
        .join(format!(".history.json.tmp.{}", std::process::id()));
    let result = (|| -> Result<()> {
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)?;
        serde_json::to_writer_pretty(&mut file, messages)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        fs::rename(&tmp, &paths.history)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn content_to_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|part| {
                part.get("text")
                    .and_then(Value::as_str)
                    .or_else(|| part.as_str())
            })
            .collect::<Vec<_>>()
            .join(""),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn accepts_and_rewrites_legacy_roles() {
        let dir = tempdir().unwrap();
        let paths = RuntimePaths::from_home(dir.path());
        fs::write(
            &paths.history,
            r#"[{"role":"human","content":"hi"},{"role":"ai","content":"hello"}]"#,
        )
        .unwrap();
        let messages = load(&paths, 10).unwrap();
        assert_eq!(messages[0].role, "user");
        let rewritten = fs::read_to_string(&paths.history).unwrap();
        assert!(!rewritten.contains("human"));
        assert!(rewritten.contains("assistant"));
    }
}
