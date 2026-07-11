use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};

use crate::paths::RuntimePaths;

pub const VALID_STATES: &[&str] = &[
    "thinking",
    "looping",
    "streaming",
    "done",
    "idle",
    "walking",
    "rest",
];

#[derive(Clone, Debug)]
pub struct SocketClient {
    path: PathBuf,
    timeout: Duration,
}

impl SocketClient {
    pub fn new(paths: &RuntimePaths) -> Self {
        Self {
            path: paths.socket.clone(),
            timeout: Duration::from_secs(2),
        }
    }

    pub fn with_path(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            timeout: Duration::from_secs(2),
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn send_line(&self, line: &str) -> Result<()> {
        let mut stream = UnixStream::connect(&self.path)
            .with_context(|| format!("connect to {}", self.path.display()))?;
        stream.set_write_timeout(Some(self.timeout))?;
        stream.write_all(line.trim_end_matches('\n').as_bytes())?;
        stream.write_all(b"\n")?;
        Ok(())
    }

    pub fn send_lines(&self, lines: &[String]) -> Result<()> {
        let mut stream = UnixStream::connect(&self.path)
            .with_context(|| format!("connect to {}", self.path.display()))?;
        stream.set_write_timeout(Some(self.timeout))?;
        for line in lines {
            stream.write_all(line.trim_end_matches('\n').as_bytes())?;
            stream.write_all(b"\n")?;
        }
        Ok(())
    }

    pub fn state(&self, state: &str) -> Result<()> {
        self.send_line(&format!("STATE {state}"))
    }
    pub fn text(&self, text: &str) -> Result<()> {
        self.send_line(&encode_text_command(text))
    }
    pub fn music(&self, enabled: bool) -> Result<()> {
        self.send_line(&format!("MUSIC {}", u8::from(enabled)))
    }
    pub fn emote(&self, name: &str, duration_frames: Option<u32>) -> Result<()> {
        let name = normalize_emote_name(name);
        let suffix = duration_frames
            .filter(|_| name != "clear")
            .map(|frames| format!(" {frames}"))
            .unwrap_or_default();
        self.send_line(&format!("EMOTE {name}{suffix}"))
    }
}

pub trait Notifier: Send + Sync {
    fn state(&self, state: &str);
    fn text(&self, text: &str);
    fn text_and_state(&self, text: &str, state: &str) {
        self.text(text);
        self.state(state);
    }
}

impl Notifier for SocketClient {
    fn state(&self, state: &str) {
        let _ = SocketClient::state(self, state);
    }
    fn text(&self, text: &str) {
        let _ = SocketClient::text(self, text);
    }
    fn text_and_state(&self, text: &str, state: &str) {
        let _ = self.send_lines(&[encode_text_command(text), format!("STATE {state}")]);
    }
}

pub fn encode_text_command(text: &str) -> String {
    format!("TEXT {}", hex::encode(text.as_bytes()))
}

pub fn normalize_emote_name(name: &str) -> String {
    let mut value = name.trim().to_ascii_lowercase();
    if let Some(stripped) = value.strip_prefix("clawd-") {
        value = stripped.to_string();
    }
    if let Some(stripped) = value.strip_suffix(".svg") {
        value = stripped.to_string();
    }
    match value.as_str() {
        "none" | "off" => "clear".to_string(),
        _ => value,
    }
}

pub fn list_emotes(pets_dir: &Path) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(pets_dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("clawd-") && name.ends_with(".svg") {
            names.push(normalize_emote_name(&name));
        }
    }
    names.sort();
    names.dedup();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn socket_text_is_utf8_hex_and_aliases_normalize() {
        assert_eq!(encode_text_command("hello 🦀"), "TEXT 68656c6c6f20f09fa680");
        assert_eq!(normalize_emote_name("clawd-happy.svg"), "happy");
        assert_eq!(normalize_emote_name("off"), "clear");
    }
}
