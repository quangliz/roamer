use crate::state::{Roamer, RoamerState};

pub fn enter_random_state(r: &mut Roamer) {
    let weights = [30, 25, 20, 10, 15]; // idle, look, jump, sleep, sit
    let choices = [
        RoamerState::Idle,
        RoamerState::Looking,
        RoamerState::Jumping,
        RoamerState::Sleeping,
        RoamerState::Sitting,
    ];

    let total: i32 = weights.iter().sum();
    let roll = r.rand_range(0, total - 1);
    let mut pick = RoamerState::Idle;

    let mut acc = 0;
    for (i, &w) in weights.iter().enumerate() {
        acc += w;
        if roll < acc {
            pick = choices[i];
            break;
        }
    }

    r.state = pick;
    r.state_timer = 0;

    match pick {
        RoamerState::Idle => {
            r.state_duration = r.rand_range(60, 150);
        }
        RoamerState::Looking => {
            r.state_duration = r.rand_range(80, 160);
        }
        RoamerState::Jumping => {
            r.jump_vy = -7.0;
            r.jump_y = 0.0;
        }
        RoamerState::Sleeping => {
            r.state_duration = r.rand_range(200, 400);
            r.sleep_z_frame = 0;
        }
        RoamerState::Sitting => {
            r.state_duration = r.rand_range(100, 250);
        }
        _ => {}
    }
}

pub fn roamer_set_agent_state(r: &mut Roamer, state: RoamerState) {
    r.state = state;
    r.state_timer = 0;
    if state == RoamerState::Done {
        r.state_duration = 60; // 3 seconds at 20 fps
        r.jump_vy = -4.0;      // small happy hop
        r.jump_y = 0.0;
    }
}

pub fn roamer_clear_speech(r: &mut Roamer) {
    r.speech_active = false;
    r.speech_timer = 0;
    r.speech_text.clear();
    if r.state == RoamerState::Speaking {
        r.state = RoamerState::Walking;
        r.state_timer = 0;
    }
}
