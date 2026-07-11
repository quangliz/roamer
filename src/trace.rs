use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::{SecondsFormat, Utc};
use serde_json::{Map, Value, json};

use crate::config::Config;
use crate::paths::RuntimePaths;

pub struct RunTrace {
    path: Option<PathBuf>,
    run_id: String,
}

impl RunTrace {
    pub fn new(paths: &RuntimePaths, config: &Config) -> Self {
        let run_id = format!(
            "{}-{}",
            Utc::now().format("%Y%m%d-%H%M%S%.3f"),
            std::process::id()
        );
        let path = if config.trace_enabled {
            let directory = config.trace_dir(paths);
            fs::create_dir_all(&directory)
                .ok()
                .map(|_| directory.join(format!("{run_id}.jsonl")))
        } else {
            None
        };
        Self { path, run_id }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn emit(&self, event: &str, fields: impl IntoIterator<Item = (String, Value)>) {
        let Some(path) = &self.path else {
            return;
        };
        let mut value = Map::from_iter([
            ("version".to_string(), json!(1)),
            (
                "ts".to_string(),
                json!(Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)),
            ),
            ("run_id".to_string(), json!(self.run_id)),
            ("event".to_string(), json!(event)),
        ]);
        value.extend(fields);
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = serde_json::to_writer(&mut file, &value);
            let _ = file.write_all(b"\n");
        }
    }
}

pub fn recent(paths: &RuntimePaths, config: &Config, limit: usize) -> Result<String> {
    let directory = config.trace_dir(paths);
    if !directory.is_dir() {
        return Ok("No Rust run traces found.".to_string());
    }
    let mut entries = fs::read_dir(&directory)?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("jsonl"))
        .collect::<Vec<_>>();
    entries.sort_by_key(|path| {
        fs::metadata(path)
            .and_then(|metadata| metadata.modified())
            .ok()
    });
    entries.reverse();
    entries.truncate(limit.max(1));
    if entries.is_empty() {
        return Ok("No Rust run traces found.".to_string());
    }
    let mut lines = vec!["Recent Roamer runs:".to_string()];
    for path in entries {
        let events = read_events(&path)?;
        let start = events
            .iter()
            .find(|event| event.get("event").and_then(Value::as_str) == Some("run_start"));
        let end = events.iter().rev().find(|event| {
            matches!(
                event.get("event").and_then(Value::as_str),
                Some("completion" | "error")
            )
        });
        let query = start
            .and_then(|event| event.get("query"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let status = end
            .and_then(|event| event.get("status"))
            .and_then(Value::as_str)
            .unwrap_or("incomplete");
        let preview: String = query.chars().take(80).collect();
        lines.push(format!(
            "- {}: {status}; {preview}",
            path.file_name().unwrap_or_default().to_string_lossy()
        ));
    }
    Ok(lines.join("\n"))
}

fn read_events(path: &Path) -> Result<Vec<Value>> {
    let file = fs::File::open(path).with_context(|| format!("open {}", path.display()))?;
    Ok(BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(&line).ok())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn emits_versioned_jsonl_events() {
        let dir = tempdir().unwrap();
        let paths = RuntimePaths::from_home(dir.path());
        let trace = RunTrace::new(&paths, &Config::default());
        trace.emit("completion", [("status".to_string(), json!("ok"))]);
        let line = fs::read_to_string(trace.path().unwrap()).unwrap();
        let value: Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(value["version"], 1);
        assert_eq!(value["event"], "completion");
    }
}
