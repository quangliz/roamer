pub mod event_loop;
pub mod input;
pub mod x11_window;

use crate::drawing::SpeechLayout;
use crate::state::Roamer;
use nix::sys::select::{FdSet, select};
use nix::sys::time::{TimeVal, TimeValLike};
use std::os::fd::AsRawFd;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use x11::xlib;
pub use x11_window::X11Window;

pub fn window_run(w: &mut X11Window, r: &mut Roamer) {
    let x11_fd = unsafe { xlib::XConnectionNumber(w.dpy) };
    let listener_fd = w.socket_server.listener.as_raw_fd();

    // Start background music playback monitor thread
    let music_playing = Arc::new(AtomicBool::new(false));
    let music_playing_clone = music_playing.clone();
    std::thread::spawn(move || {
        loop {
            let is_playing = check_music_playback();
            music_playing_clone.store(is_playing, Ordering::Relaxed);
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
    });

    while !crate::daemon::signals::should_quit() {
        // Update music playing flag from thread
        r.music_playing = music_playing.load(Ordering::Relaxed);

        // 1. Drain X Events
        unsafe {
            event_loop::drain_x_events(w.dpy, r, &w.back_cr, w.screen_width);
        }

        // 2. State Machine Update
        crate::state::behavior::roamer_update(r, w.screen_width);

        // 3. Compute Speech Bubble Layout for shape input and drawing
        let mut speech = SpeechLayout::default();
        crate::drawing::bubble::roamer_get_speech_layout(
            &w.back_cr,
            r,
            w.screen_width,
            &mut speech,
        );

        // 4. Draw Frame to Back Buffer
        w.back_cr.set_operator(cairo::Operator::Source);
        w.back_cr.set_source_rgba(0.0, 0.0, 0.0, 0.0);
        let _ = w.back_cr.paint();
        w.back_cr.set_operator(cairo::Operator::Over);

        crate::drawing::canvas::roamer_draw(&w.back_cr, r, w.screen_width);

        // 5. Update Window Shape Input Region from visible pixels (Click-through)
        unsafe {
            input::update_input_shape(w.dpy, w.win, r, &speech, &w.back_surface);
        }

        // 6. Blit Back Buffer to Front Window
        w.cr.set_operator(cairo::Operator::Source);
        let _ = w.cr.set_source_surface(&w.back_surface, 0.0, 0.0);
        let _ = w.cr.paint();
        w.surface.flush();
        unsafe {
            xlib::XFlush(w.dpy);
        }

        // 7. Non-blocking Select Loop
        let mut read_fds = FdSet::new();
        unsafe {
            read_fds.insert(std::os::fd::BorrowedFd::borrow_raw(x11_fd));
            read_fds.insert(std::os::fd::BorrowedFd::borrow_raw(listener_fd));
        }

        let mut max_fd = std::cmp::max(x11_fd, listener_fd);

        if let Some(ref client) = w.socket_server.client {
            let client_fd = client.as_raw_fd();
            unsafe {
                read_fds.insert(std::os::fd::BorrowedFd::borrow_raw(client_fd));
            }
            max_fd = std::cmp::max(max_fd, client_fd);
        }

        let mut timeout = TimeVal::microseconds(crate::state::FRAME_US as i64);

        let select_ret = select(
            max_fd + 1,
            Some(&mut read_fds),
            None,
            None,
            Some(&mut timeout),
        );

        if let Ok(n) = select_ret
            && n > 0
        {
            // Check new connections
            let has_conn =
                unsafe { read_fds.contains(std::os::fd::BorrowedFd::borrow_raw(listener_fd)) };
            if has_conn {
                w.socket_server.handle_connections();
            }
            // Check client commands
            if let Some(ref client) = w.socket_server.client {
                let client_fd = client.as_raw_fd();
                let has_data =
                    unsafe { read_fds.contains(std::os::fd::BorrowedFd::borrow_raw(client_fd)) };
                if has_data {
                    w.socket_server.handle_client_data(r);
                }
            }
        }
    }
}

fn check_music_playback() -> bool {
    if let Ok(output) = Command::new("busctl")
        .args(["--user", "list"])
        .output()
    {
        if let Ok(stdout) = std::str::from_utf8(&output.stdout) {
            for line in stdout.lines() {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if let Some(service) = parts.first() {
                    if service.contains("org.mpris.MediaPlayer2") {
                        if let Ok(prop_output) = Command::new("busctl")
                            .args([
                                "--user",
                                "get-property",
                                service,
                                "/org/mpris/MediaPlayer2",
                                "org.mpris.MediaPlayer2.Player",
                                "PlaybackStatus",
                            ])
                            .output()
                        {
                            if let Ok(prop_stdout) = std::str::from_utf8(&prop_output.stdout) {
                                if prop_stdout.contains("\"Playing\"") {
                                    return true;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    false
}
