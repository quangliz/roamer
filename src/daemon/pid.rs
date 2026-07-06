use std::path::PathBuf;
use std::fs;

fn get_pid_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home).join(".roamer/roamer.pid")
}

pub fn daemon_write_pid() {
    let path = get_pid_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let pid = std::process::id();
    let _ = fs::write(&path, format!("{}\n", pid));
}

pub fn daemon_remove_pid() {
    let path = get_pid_path();
    let _ = fs::remove_file(path);
}

pub fn daemon_read_pid() -> Option<i32> {
    let path = get_pid_path();
    if let Ok(content) = fs::read_to_string(path) {
        if let Ok(pid) = content.trim().parse::<i32>() {
            return Some(pid);
        }
    }
    None
}
