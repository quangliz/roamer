use crate::state::{Roamer, RoamerState};

pub fn enter_random_state(r: &mut Roamer) {
    let weights = [45, 20, 10]; // idle, jump, sleep
    let choices = [
        RoamerState::Idle,
        RoamerState::Jumping,
        RoamerState::Sleeping,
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
        RoamerState::Jumping => {
            r.jump_vy = -7.0;
            r.jump_y = 0.0;
        }
        RoamerState::Sleeping => {
            r.state_duration = r.rand_range(200, 400);
            r.sleep_z_frame = 0;
        }
        _ => {}
    }
}

pub fn roamer_set_agent_state(r: &mut Roamer, state: RoamerState) {
    r.state = state;
    r.state_timer = 0;
    match state {
        RoamerState::Done => {
            r.state_duration = 60; // 3 seconds at 20 fps
            r.jump_vy = -4.0; // small happy hop
            r.jump_y = 0.0;
        }
        RoamerState::Idle => {
            r.state_duration = 160; // one visible idle cycle, then resume walking
            r.jump_vy = 0.0;
            r.jump_y = 0.0;
        }
        _ => {}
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

#[cfg(test)]
mod tests {
    use super::roamer_set_agent_state;
    use crate::state::behavior::roamer_update;
    use crate::state::{Roamer, RoamerState};

    #[test]
    fn explicit_idle_state_animates_then_returns_to_walking() {
        let mut r = Roamer::new(0.0);
        roamer_set_agent_state(&mut r, RoamerState::Idle);

        assert_eq!(r.state, RoamerState::Idle);
        assert_eq!(r.state_duration, 160);
        assert_eq!(r.jump_y, 0.0);
        assert_eq!(r.jump_vy, 0.0);
    }

    #[test]
    fn explicit_idle_state_expires_back_to_walking() {
        let mut r = Roamer::new(0.0);
        roamer_set_agent_state(&mut r, RoamerState::Idle);

        for _ in 0..=160 {
            roamer_update(&mut r, 800);
        }

        assert_eq!(r.state, RoamerState::Walking);
    }
}
