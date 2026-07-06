use std::sync::atomic::{AtomicBool, Ordering};

pub static QUIT_FLAG: AtomicBool = AtomicBool::new(false);

pub fn request_quit() {
    QUIT_FLAG.store(true, Ordering::Relaxed);
}

pub fn should_quit() -> bool {
    QUIT_FLAG.load(Ordering::Relaxed)
}

extern "C" fn handle_sig(_sig: libc::c_int) {
    request_quit();
}

pub fn daemon_setup_signals() {
    unsafe {
        libc::signal(libc::SIGINT, handle_sig as *const () as usize);
        libc::signal(libc::SIGTERM, handle_sig as *const () as usize);
    }
}
