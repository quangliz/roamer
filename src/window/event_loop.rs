use crate::drawing::SpeechLayout;
use crate::state::behavior::launch_roamer_ask;
use crate::state::transition::{roamer_clear_speech, roamer_set_agent_state};
use crate::state::{CHAR_H, CHAR_W, Roamer, RoamerState};
use x11::xlib;

pub fn point_in_rect(x: i32, y: i32, rx: f64, ry: f64, rw: f64, rh: f64) -> bool {
    x >= rx as i32 && x <= (rx + rw) as i32 && y >= ry as i32 && y <= (ry + rh) as i32
}

fn can_open_prompt(state: RoamerState) -> bool {
    matches!(
        state,
        RoamerState::Walking
            | RoamerState::Idle
            | RoamerState::Looking
            | RoamerState::Sleeping
            | RoamerState::Sitting
            | RoamerState::Hover
            | RoamerState::Done
    )
}

/// Drains pending X events and mutates roamer interaction state.
///
/// # Safety
///
/// `dpy` must be a valid, open Xlib display pointer. The caller must ensure
/// this function is called from the thread that owns event processing for that
/// display, with no concurrent Xlib calls on the same connection.
pub unsafe fn drain_x_events(
    dpy: *mut xlib::Display,
    r: &mut Roamer,
    back_cr: &cairo::Context,
    screen_width: i32,
) {
    unsafe {
        while xlib::XPending(dpy) > 0 {
            let mut ev = std::mem::zeroed::<xlib::XEvent>();
            xlib::XNextEvent(dpy, &mut ev);

            let event_type = ev.type_;
            if event_type == xlib::EnterNotify {
                let cross = ev.crossing;
                if point_in_rect(
                    cross.x,
                    cross.y,
                    r.x,
                    r.y + r.jump_y,
                    CHAR_W as f64,
                    CHAR_H as f64,
                ) && (r.state == RoamerState::Walking
                    || r.state == RoamerState::Idle
                    || r.state == RoamerState::Looking
                    || r.state == RoamerState::Sitting
                    || r.state == RoamerState::Sleeping)
                {
                    roamer_set_agent_state(r, RoamerState::Hover);
                }
            } else if event_type == xlib::LeaveNotify {
                if r.state == RoamerState::Hover {
                    roamer_set_agent_state(r, RoamerState::Walking);
                }
            } else if event_type == xlib::ButtonPress {
                let btn = ev.button;
                let mut speech = SpeechLayout::default();
                crate::drawing::bubble::roamer_get_speech_layout(
                    back_cr,
                    r,
                    screen_width,
                    &mut speech,
                );

                if speech.active
                    && point_in_rect(
                        btn.x,
                        btn.y,
                        speech.close_x,
                        speech.close_y,
                        speech.close_w,
                        speech.close_h,
                    )
                {
                    roamer_clear_speech(r);
                } else if speech.active
                    && point_in_rect(
                        btn.x,
                        btn.y,
                        speech.continue_x,
                        speech.continue_y,
                        speech.continue_w,
                        speech.continue_h,
                    )
                {
                    roamer_clear_speech(r);
                    launch_roamer_ask();
                } else if btn.button == 1
                    && can_open_prompt(r.state)
                    && point_in_rect(
                        btn.x,
                        btn.y,
                        r.x,
                        r.y + r.jump_y,
                        CHAR_W as f64,
                        CHAR_H as f64,
                    )
                {
                    launch_roamer_ask();
                    roamer_set_agent_state(r, RoamerState::Walking);
                }
            }
        }
    }
}
