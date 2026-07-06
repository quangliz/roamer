use crate::state::transition::enter_random_state;
use crate::state::{CHAR_W, Roamer, RoamerState};
use std::process::Command;

pub fn roamer_update(r: &mut Roamer, screen_width: i32) {
    r.tick += 1;

    if !r.emote_slug.is_empty() && r.emote_timer > 0 {
        r.emote_timer -= 1;
        if r.emote_timer == 0 {
            r.emote_slug.clear();
        }
    }

    // speech countdown
    if r.speech_active && r.speech_timer > 0 {
        r.speech_timer -= 1;
        if r.speech_timer == 0 {
            r.speech_active = false;
            r.speech_text.clear();
            if r.state == RoamerState::Speaking {
                r.state = RoamerState::Walking;
                r.state_timer = 0;
            }
        }
    }

    // blink
    r.blink_timer -= 1;
    if r.blink_timer <= 0 {
        if r.is_blinking {
            r.is_blinking = false;
            r.blink_timer = r.rand_range(80, 200);
        } else {
            r.is_blinking = true;
            r.blink_timer = 6;
        }
    }

    match r.state {
        RoamerState::Walking => update_walking(r, screen_width),
        RoamerState::Idle => update_idle(r),
        RoamerState::Looking => update_looking(r),
        RoamerState::Jumping => update_jumping(r),
        RoamerState::Sleeping => update_sleeping(r),
        RoamerState::Sitting => update_sitting(r),
        RoamerState::Thinking => update_thinking(r),
        RoamerState::Looping => update_looping(r),
        RoamerState::Streaming => update_streaming(r),
        RoamerState::Done => update_done(r),
        RoamerState::Hover => update_hover(r),
        RoamerState::Speaking => update_speaking(r),
    }
}

fn update_walking(r: &mut Roamer, screen_width: i32) {
    r.walk_cycle += 0.15;
    r.x += r.vx * (r.direction as f64);

    let max_x = (screen_width - CHAR_W - 20) as f64;
    if r.x > max_x {
        r.x = max_x;
        r.direction = -1;
    } else if r.x < 20.0 {
        r.x = 20.0;
        r.direction = 1;
    }

    r.state_timer += 1;
    if r.state_timer > 120 && r.rand_double() < 0.008 {
        enter_random_state(r);
    }
}

fn update_idle(r: &mut Roamer) {
    r.state_timer += 1;
    if r.state_timer > r.state_duration {
        r.state = RoamerState::Walking;
        r.state_timer = 0;
    }
}

fn update_looking(r: &mut Roamer) {
    r.state_timer += 1;
    if r.state_timer == r.state_duration / 3 || r.state_timer == (r.state_duration * 2) / 3 {
        r.direction *= -1;
    }
    if r.state_timer > r.state_duration {
        r.state = RoamerState::Walking;
        r.state_timer = 0;
    }
}

fn update_jumping(r: &mut Roamer) {
    r.jump_vy += 0.5;
    r.jump_y += r.jump_vy;
    if r.jump_y >= 0.0 {
        r.jump_y = 0.0;
        r.jump_vy = 0.0;
        r.state = RoamerState::Walking;
        r.state_timer = 0;
    }
}

fn update_sleeping(r: &mut Roamer) {
    r.state_timer += 1;
    if r.tick % 30 == 0 {
        r.sleep_z_frame = (r.sleep_z_frame + 1) % 3;
    }
    if r.state_timer > r.state_duration {
        r.state = RoamerState::Walking;
        r.state_timer = 0;
    }
}

fn update_sitting(r: &mut Roamer) {
    r.state_timer += 1;
    if r.state_timer > r.state_duration {
        r.state = RoamerState::Walking;
        r.state_timer = 0;
    }
}

fn update_thinking(r: &mut Roamer) {
    r.state_timer += 1;
    r.walk_cycle += 0.05;
}

fn update_looping(r: &mut Roamer) {
    r.state_timer += 1;
    r.walk_cycle += 0.15;
}

fn update_streaming(r: &mut Roamer) {
    r.state_timer += 1;
    r.walk_cycle += 0.05;
}

fn update_done(r: &mut Roamer) {
    r.state_timer += 1;
    if r.jump_y < 0.0 || r.jump_vy != 0.0 {
        r.jump_vy += 0.5;
        r.jump_y += r.jump_vy;
        if r.jump_y >= 0.0 {
            r.jump_y = 0.0;
            r.jump_vy = 0.0;
        }
    }
    if r.state_timer > r.state_duration {
        r.state = RoamerState::Walking;
        r.state_timer = 0;
    }
}

fn update_hover(r: &mut Roamer) {
    r.state_timer += 1;
    r.walk_cycle += 0.05;
}

fn update_speaking(r: &mut Roamer) {
    r.state_timer += 1;
    r.walk_cycle += 0.05;
}

pub fn launch_roamer_ask() {
    if let Ok(exe_path) = std::env::current_exe()
        && let Some(exe_dir) = exe_path.parent()
    {
        let sibling_path = exe_dir.join("roamer-ask");
        if sibling_path.is_file() {
            let _ = Command::new(sibling_path).spawn();
            return;
        }
    }

    let installed_path = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/usr/local"))
        .join(".roamer")
        .join("bin")
        .join("roamer-ask");

    let _ = Command::new(installed_path).spawn();
}
