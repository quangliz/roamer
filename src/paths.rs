use std::env;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuntimePaths {
    pub home: PathBuf,
    pub config: PathBuf,
    pub credentials: PathBuf,
    pub socket: PathBuf,
    pub pid: PathBuf,
    pub history: PathBuf,
    pub context: PathBuf,
    pub legacy_context: PathBuf,
    pub memory_db: PathBuf,
    pub traces: PathBuf,
    pub skills: PathBuf,
}

impl RuntimePaths {
    pub fn discover() -> Self {
        if let Some(home) = env::var_os("ROAMER_HOME").filter(|value| !value.is_empty()) {
            return Self::from_home(home);
        }

        let home = env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join(".roamer");
        Self::from_home(home)
    }

    pub fn from_home(home: impl Into<PathBuf>) -> Self {
        let home = home.into();
        Self {
            config: home.join("config.json"),
            credentials: home.join("credentials.json"),
            socket: home.join("roamer.sock"),
            pid: home.join("roamer.pid"),
            history: home.join("history.json"),
            context: home.join("context.json"),
            legacy_context: home.join("working_notes.json"),
            memory_db: home.join("roamer_memory.db"),
            traces: home.join("traces"),
            skills: home.join("skills"),
            home,
        }
    }

    pub fn ensure_home(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.home)
    }

    pub fn resolve_home_relative(&self, value: &Path) -> PathBuf {
        if value.is_absolute() {
            value.to_path_buf()
        } else {
            self.home.join(value)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_every_runtime_path_from_one_home() {
        let paths = RuntimePaths::from_home("/tmp/roamer-test-home");
        assert_eq!(
            paths.socket,
            PathBuf::from("/tmp/roamer-test-home/roamer.sock")
        );
        assert_eq!(
            paths.credentials,
            PathBuf::from("/tmp/roamer-test-home/credentials.json")
        );
        assert_eq!(
            paths.legacy_context,
            PathBuf::from("/tmp/roamer-test-home/working_notes.json")
        );
    }
}
