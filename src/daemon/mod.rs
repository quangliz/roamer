pub mod pid;
pub mod signals;

pub use pid::{daemon_read_pid, daemon_write_pid, daemon_remove_pid};
pub use signals::{daemon_setup_signals, request_quit, should_quit};

pub fn daemon_fork() -> Result<i32, String> {
    unsafe {
        let pid = libc::fork();
        if pid < 0 {
            return Err("fork failed".to_string());
        }
        if pid > 0 {
            println!("Roamer started in background (PID {})", pid);
            return Ok(1); // parent
        }
        
        // child process
        libc::setsid();
        let dev_null = std::ffi::CString::new("/dev/null").unwrap();
        let fd = libc::open(dev_null.as_ptr(), libc::O_RDWR);
        if fd >= 0 {
            libc::dup2(fd, libc::STDIN_FILENO);
            libc::dup2(fd, libc::STDOUT_FILENO);
            libc::dup2(fd, libc::STDERR_FILENO);
            if fd > 2 {
                libc::close(fd);
            }
        }
        Ok(0) // child continues
    }
}
