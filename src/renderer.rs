use anyhow::{Result, anyhow};
use nix::sys::signal::{self, Signal};
use nix::unistd::Pid;

use crate::daemon;
use crate::state::{CHAR_H, Roamer};
use crate::window::X11Window;

pub fn stop() -> Result<()> {
    let Some(pid) = daemon::daemon_read_pid() else {
        return Err(anyhow!("no roamer is running (no PID file)"));
    };

    let target = Pid::from_raw(pid);
    match signal::kill(target, Signal::SIGTERM) {
        Ok(()) => {
            println!("Stopped roamer (PID {pid})");
            daemon::daemon_remove_pid();
            Ok(())
        }
        Err(error) => {
            daemon::daemon_remove_pid();
            Err(anyhow!("failed to stop PID {pid}: {error}"))
        }
    }
}

pub fn run(daemon_mode: bool) -> Result<()> {
    if daemon_mode {
        match daemon::daemon_fork().map_err(|error| anyhow!(error))? {
            0 => {}
            _ => return Ok(()),
        }
    }

    daemon::daemon_setup_signals();
    daemon::daemon_write_pid();
    let result = run_window();
    daemon::daemon_remove_pid();
    result
}

fn run_window() -> Result<()> {
    let mut window = X11Window::new().map_err(|error| anyhow!(error))?;
    let ground_y = (window.screen_height - CHAR_H - 4) as f64;
    let mut roamer = Roamer::new(ground_y);
    crate::window::window_run(&mut window, &mut roamer);
    Ok(())
}
