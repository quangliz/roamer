use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;

use anyhow::{Context, Result};
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::paths::RuntimePaths;

const MAX_NOTES: usize = 20;
const MAX_NOTE_CHARS: usize = 1200;
const MAX_SUMMARY: usize = 20;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ContextNote {
    pub id: u64,
    pub text: String,
    pub source: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ContextSummary {
    pub text: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ContextDocument {
    pub version: u32,
    pub updated_at: String,
    pub notes: Vec<ContextNote>,
    pub summary: Vec<ContextSummary>,
}

impl Default for ContextDocument {
    fn default() -> Self {
        let now = now();
        Self {
            version: 1,
            updated_at: now,
            notes: Vec::new(),
            summary: Vec::new(),
        }
    }
}

pub fn load(paths: &RuntimePaths) -> Result<ContextDocument> {
    if paths.context.exists() {
        let data = fs::read(&paths.context)
            .with_context(|| format!("read {}", paths.context.display()))?;
        return serde_json::from_slice(&data)
            .with_context(|| format!("parse {}", paths.context.display()));
    }

    let document = if paths.legacy_context.exists() {
        import_legacy(paths)?
    } else {
        ContextDocument::default()
    };
    save(paths, &document)?;
    Ok(document)
}

pub fn add_note(paths: &RuntimePaths, text: &str, source: &str) -> Result<Option<u64>> {
    let text = trim(text, MAX_NOTE_CHARS);
    if text.is_empty() {
        return Ok(None);
    }
    let mut document = load(paths)?;
    let id = document.notes.iter().map(|item| item.id).max().unwrap_or(0) + 1;
    document.notes.push(ContextNote {
        id,
        text,
        source: source.to_string(),
        created_at: now(),
    });
    if document.notes.len() > MAX_NOTES {
        document.notes.drain(..document.notes.len() - MAX_NOTES);
    }
    save(paths, &document)?;
    Ok(Some(id))
}

pub fn append_summary(
    paths: &RuntimePaths,
    entries: impl IntoIterator<Item = String>,
    max_entries: usize,
) -> Result<usize> {
    let mut document = load(paths)?;
    let mut count = 0;
    for entry in entries {
        let text = trim(&entry, 300);
        if text.is_empty() {
            continue;
        }
        document.summary.push(ContextSummary {
            text,
            created_at: now(),
        });
        count += 1;
    }
    let limit = max_entries.clamp(1, MAX_SUMMARY);
    if document.summary.len() > limit {
        document.summary.drain(..document.summary.len() - limit);
    }
    save(paths, &document)?;
    Ok(count)
}

pub fn clear(paths: &RuntimePaths) -> Result<(usize, usize)> {
    let mut document = load(paths)?;
    let counts = (document.notes.len(), document.summary.len());
    document.notes.clear();
    document.summary.clear();
    save(paths, &document)?;
    Ok(counts)
}

pub fn format(paths: &RuntimePaths) -> Result<String> {
    let document = load(paths)?;
    if document.notes.is_empty() && document.summary.is_empty() {
        return Ok("No short-term context found.".to_string());
    }
    let mut lines = Vec::new();
    if !document.summary.is_empty() {
        lines.push("Context summary:".to_string());
        lines.extend(
            document
                .summary
                .iter()
                .map(|item| format!("- {}", item.text)),
        );
    }
    if !document.notes.is_empty() {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.push("Working notes:".to_string());
        lines.extend(
            document
                .notes
                .iter()
                .map(|item| format!("- [{}] {}", item.id, item.text)),
        );
    }
    Ok(lines.join("\n"))
}

fn import_legacy(paths: &RuntimePaths) -> Result<ContextDocument> {
    let data = fs::read(&paths.legacy_context)?;
    let value: Value = serde_json::from_slice(&data).unwrap_or(Value::Null);
    let mut document = ContextDocument::default();
    if let Some(notes) = value.get("notes").and_then(Value::as_array) {
        for item in notes {
            let text = item.get("text").and_then(Value::as_str).unwrap_or_default();
            let text = trim(text, MAX_NOTE_CHARS);
            if text.is_empty() {
                continue;
            }
            document.notes.push(ContextNote {
                id: item
                    .get("id")
                    .and_then(Value::as_u64)
                    .unwrap_or_else(|| document.notes.len() as u64 + 1),
                text,
                source: item
                    .get("source")
                    .and_then(Value::as_str)
                    .unwrap_or("legacy")
                    .to_string(),
                created_at: item
                    .get("created_at")
                    .and_then(Value::as_str)
                    .unwrap_or(&document.updated_at)
                    .to_string(),
            });
        }
    }
    if let Some(summary) = value.get("conversation_summary").and_then(Value::as_array) {
        for item in summary {
            let text = item
                .get("text")
                .and_then(Value::as_str)
                .or_else(|| item.as_str())
                .unwrap_or_default();
            if !text.trim().is_empty() {
                document.summary.push(ContextSummary {
                    text: trim(text, 300),
                    created_at: now(),
                });
            }
        }
    }
    if let Some(work) = value.get("work").and_then(Value::as_object) {
        let snapshot = legacy_work_snapshot(work);
        if !snapshot.is_empty() {
            document.summary.push(ContextSummary {
                text: format!("Imported legacy work snapshot: {snapshot}"),
                created_at: now(),
            });
        }
    }
    document.notes.truncate(MAX_NOTES);
    if document.summary.len() > MAX_SUMMARY {
        document
            .summary
            .drain(..document.summary.len() - MAX_SUMMARY);
    }
    Ok(document)
}

fn legacy_work_snapshot(work: &serde_json::Map<String, Value>) -> String {
    let mut parts = Vec::new();
    if let Some(focus) = work
        .get("focus")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
    {
        parts.push(format!("focus={focus}"));
    }
    if let Some(items) = work.get("items").and_then(Value::as_array) {
        for kind in ["task", "blocker", "decision"] {
            let values: Vec<_> = items
                .iter()
                .filter(|item| item.get("kind").and_then(Value::as_str) == Some(kind))
                .filter(|item| {
                    kind == "decision"
                        || item.get("status").and_then(Value::as_str).unwrap_or("open") == "open"
                })
                .filter_map(|item| item.get("text").and_then(Value::as_str))
                .collect();
            if !values.is_empty() {
                parts.push(format!("{kind}s={}", values.join("; ")));
            }
        }
    }
    parts.join(" | ")
}

fn save(paths: &RuntimePaths, document: &ContextDocument) -> Result<()> {
    paths.ensure_home()?;
    let mut document = document.clone();
    document.updated_at = now();
    let tmp = paths
        .home
        .join(format!(".context.json.tmp.{}", std::process::id()));
    let result = (|| -> Result<()> {
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)?;
        serde_json::to_writer_pretty(&mut file, &document)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        fs::rename(&tmp, &paths.context)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn trim(value: &str, max_chars: usize) -> String {
    let value = value.trim();
    if value.chars().count() <= max_chars {
        return value.to_string();
    }
    value
        .chars()
        .take(max_chars.saturating_sub(3))
        .collect::<String>()
        + "..."
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn imports_notes_summary_and_work_snapshot_once() {
        let dir = tempdir().unwrap();
        let paths = RuntimePaths::from_home(dir.path());
        fs::write(&paths.legacy_context, r#"{
          "notes":[{"id":3,"text":"keep this","source":"cli"}],
          "conversation_summary":[{"text":"human: old question"}],
          "work":{"focus":"ship Rust","items":[{"kind":"task","status":"open","text":"finish tests"},{"kind":"decision","text":"one binary"}]}
        }"#).unwrap();
        let first = load(&paths).unwrap();
        assert_eq!(first.notes[0].id, 3);
        assert!(
            first
                .summary
                .iter()
                .any(|item| item.text.contains("ship Rust"))
        );
        fs::write(&paths.legacy_context, "{}").unwrap();
        let second = load(&paths).unwrap();
        assert_eq!(second.notes.len(), 1);
    }
}
