pub mod daemon;
pub mod drawing;
pub mod mascot;
pub mod socket;
pub mod state;
pub mod window;

use crate::state::{CHAR_H, Roamer};
use crate::window::X11Window;
use nix::sys::signal::{self, Signal};
use nix::unistd::Pid;

fn main() {
    let mut daemon_mode = false;
    let args: Vec<String> = std::env::args().collect();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--daemon" | "-d" => {
                daemon_mode = true;
            }
            "--stop" | "-s" => {
                if let Some(pid) = daemon::daemon_read_pid() {
                    let target_pid = Pid::from_raw(pid);
                    match signal::kill(target_pid, Signal::SIGTERM) {
                        Ok(_) => {
                            println!("Stopped roamer (PID {})", pid);
                            daemon::daemon_remove_pid();
                        }
                        Err(e) => {
                            eprintln!("kill: {}", e);
                            daemon::daemon_remove_pid(); // clean stale pid
                        }
                    }
                } else {
                    eprintln!("No roamer running (no PID file)");
                }
                std::process::exit(0);
            }
            "--help" | "-h" => {
                println!(
                    "Usage: roamer [OPTIONS]\n  \
                     --daemon, -d   Fork to background\n  \
                     --stop,   -s   Stop a running daemon\n  \
                     --help,   -h   Show this help"
                );
                std::process::exit(0);
            }
            _ => {}
        }
        i += 1;
    }

    // Daemonize if requested
    if daemon_mode {
        match daemon::daemon_fork() {
            Ok(0) => {}                     // child continues
            Ok(_) => std::process::exit(0), // parent exits
            Err(e) => {
                eprintln!("Failed to daemonize: {}", e);
                std::process::exit(1);
            }
        }
    }

    daemon::daemon_setup_signals();
    daemon::daemon_write_pid();

    // Init X11 window
    let mut win = match X11Window::new() {
        Ok(w) => w,
        Err(e) => {
            eprintln!("Window initialization error: {}", e);
            daemon::daemon_remove_pid();
            std::process::exit(1);
        }
    };

    // Init roamer at ground height
    let ground_y = (win.screen_height - CHAR_H - 4) as f64;
    let mut roamer = Roamer::new(ground_y);

    // Run the main event loop
    window::window_run(&mut win, &mut roamer);

    // Cleanup PID on graceful exit
    daemon::daemon_remove_pid();
}
