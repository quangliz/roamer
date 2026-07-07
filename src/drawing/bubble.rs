use crate::drawing::SpeechLayout;
use crate::drawing::text::get_wrapped_text_dimensions;
use crate::state::{CHAR_H, CHAR_W, Roamer, RoamerState};

const PET_VIEWBOX_Y: f64 = -25.0;
const PET_VIEWBOX_H: f64 = 45.0;
const SPEECH_GAP: f64 = 10.0;

pub fn roamer_get_speech_layout(
    cr: &cairo::Context,
    r: &Roamer,
    screen_width: i32,
    layout: &mut SpeechLayout,
) {
    *layout = SpeechLayout::default();
    if !r.speech_active || r.speech_text.is_empty() {
        return;
    }

    let mut max_text_w = 320.0;
    if screen_width > 0 {
        max_text_w = (screen_width as f64) - 80.0;
        max_text_w = max_text_w.clamp(220.0, 600.0);
    }

    let (text_w, text_h) = get_wrapped_text_dimensions(cr, &r.speech_text, max_text_w);

    let pad_x = 12.0;
    let button_h = 16.0;
    let controls_h = button_h + 8.0;

    let mut bubble_w = text_w + pad_x * 2.0;
    if bubble_w < 190.0 {
        bubble_w = 190.0;
    }
    if bubble_w > max_text_w + pad_x * 2.0 {
        bubble_w = max_text_w + pad_x * 2.0;
    }

    let mut bubble_h = text_h + 18.0 + controls_h;
    if bubble_h < 58.0 {
        bubble_h = 58.0;
    }

    let base_x = r.x;
    let base_y = r.y + r.jump_y;
    let pet_center_x = base_x + (CHAR_W as f64) / 2.0;

    let mut bx = pet_center_x - bubble_w / 2.0;
    if bx < 10.0 {
        bx = 10.0;
    }
    if screen_width > 0 && bx + bubble_w > (screen_width as f64) - 10.0 {
        bx = (screen_width as f64) - bubble_w - 10.0;
        if bx < 10.0 {
            bx = 10.0;
        }
    }

    let pet_top_y = base_y + speech_anchor_top_offset(r);
    let mut by = pet_top_y - bubble_h - SPEECH_GAP;
    if by < 10.0 {
        by = 10.0;
    }

    layout.active = true;
    layout.bubble_x = bx;
    layout.bubble_y = by;
    layout.bubble_w = bubble_w;
    layout.bubble_h = bubble_h;
    layout.text_x = bx + pad_x;
    layout.text_y = by + 9.0;
    layout.text_w = bubble_w - pad_x * 2.0;
    layout.line_h = 0.0;
    layout.close_w = 18.0;
    layout.close_h = 16.0;
    layout.continue_w = 24.0;
    layout.continue_h = button_h;
    layout.continue_x = bx + bubble_w - layout.continue_w - 7.0;
    layout.continue_y = by + bubble_h - layout.continue_h - 6.0;
    layout.close_x = layout.continue_x - layout.close_w - 6.0;
    layout.close_y = layout.continue_y;
}

fn speech_anchor_top_offset(r: &Roamer) -> f64 {
    let pet_y = match r.state {
        RoamerState::Sleeping if r.emote_slug.is_empty() => 9.0,
        RoamerState::Jumping | RoamerState::Done if r.emote_slug.is_empty() => {
            6.0 + happy_bounce_y(r.tick as f64)
        }
        _ => 6.0,
    };
    (pet_y - PET_VIEWBOX_Y) * (CHAR_H as f64 / PET_VIEWBOX_H)
}

fn happy_bounce_y(phase: f64) -> f64 {
    let frame = phase.rem_euclid(20.0);
    let samples = [
        (0.0, 0.0),
        (3.0, 0.0),
        (4.0, 0.0),
        (8.0, -10.0),
        (10.0, -12.0),
        (12.0, -10.0),
        (16.0, 0.0),
        (17.0, 0.0),
        (20.0, 0.0),
    ];
    sample_linear(&samples, frame)
}

fn sample_linear(samples: &[(f64, f64)], value: f64) -> f64 {
    for pair in samples.windows(2) {
        let (left_x, left_y) = pair[0];
        let (right_x, right_y) = pair[1];
        if value <= right_x {
            let span = (right_x - left_x).max(0.000001);
            let t = ((value - left_x) / span).clamp(0.0, 1.0);
            return left_y + (right_y - left_y) * t;
        }
    }
    samples.last().map(|(_, y)| *y).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::{CHAR_H, speech_anchor_top_offset};
    use crate::state::{Roamer, RoamerState};

    #[test]
    fn speech_anchor_uses_visible_body_top_not_sprite_top() {
        let r = Roamer::new(0.0);

        assert!(speech_anchor_top_offset(&r) > (CHAR_H as f64) * 0.5);
    }

    #[test]
    fn speech_anchor_tracks_happy_jump_pose() {
        let mut r = Roamer::new(0.0);
        r.state = RoamerState::Done;
        r.tick = 0;
        let low = speech_anchor_top_offset(&r);
        r.tick = 10;
        let high = speech_anchor_top_offset(&r);

        assert!(high < low);
    }
}
