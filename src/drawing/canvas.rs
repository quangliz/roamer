use crate::drawing::SpeechLayout;
use crate::drawing::text::{create_text_layout, draw_wrapped_text};
use crate::mascot::{
    AnimatedPetAsset, draw_animated_pet_asset, draw_pet_asset, draw_pet_asset_at_phase,
};
use crate::state::{CHAR_H, CHAR_W, Roamer, RoamerState};
use pangocairo::functions::show_layout;

type Color = (f64, f64, f64, f64);

const UI_BG: Color = (0.0, 0.0, 0.0, 0.90);
const ROAMER_COLOR: Color = (0.87, 0.53, 0.43, 0.96);
const UI_TEXT: Color = (0.87, 0.53, 0.43, 1.00);
const MUSIC_NOTE: Color = (1.0, 0.84, 0.0, 1.00);
const MUSIC_NOTE_ALT: Color = (1.0, 0.96, 0.45, 1.00);
const PET_VIEWBOX_X: f64 = -15.0;
const PET_VIEWBOX_Y: f64 = -25.0;
const PET_VIEWBOX_W: f64 = 45.0;
const PET_VIEWBOX_H: f64 = 45.0;
const BUBBLE_RADIUS: f64 = 8.0;
const CONTROL_RADIUS: f64 = 5.0;

fn set_color(cr: &cairo::Context, color: Color) {
    cr.set_source_rgba(color.0, color.1, color.2, color.3);
}

fn rounded_rect_path(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, radius: f64) {
    let radius = radius.min(w / 2.0).min(h / 2.0);
    let x = x.round();
    let y = y.round();
    let w = w.round();
    let h = h.round();

    cr.new_sub_path();
    cr.arc(
        x + w - radius,
        y + radius,
        radius,
        -std::f64::consts::FRAC_PI_2,
        0.0,
    );
    cr.arc(
        x + w - radius,
        y + h - radius,
        radius,
        0.0,
        std::f64::consts::FRAC_PI_2,
    );
    cr.arc(
        x + radius,
        y + h - radius,
        radius,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
    );
    cr.arc(
        x + radius,
        y + radius,
        radius,
        std::f64::consts::PI,
        std::f64::consts::PI * 1.5,
    );
    cr.close_path();
}

fn fill_rounded_rect(
    cr: &cairo::Context,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    radius: f64,
    color: Color,
) {
    set_color(cr, color);
    rounded_rect_path(cr, x, y, w, h, radius);
    let _ = cr.fill();
}

fn stroke_rounded_rect(
    cr: &cairo::Context,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    radius: f64,
    line_w: f64,
    color: Color,
) {
    set_color(cr, color);
    cr.set_line_width(line_w);
    let offset = line_w / 2.0;
    rounded_rect_path(cr, x + offset, y + offset, w - line_w, h - line_w, radius);
    let _ = cr.stroke();
}

fn draw_ascii_label(
    cr: &cairo::Context,
    label: &str,
    x: f64,
    y: f64,
    max_width: f64,
    font_size: i32,
    color: Color,
) {
    let layout = create_text_layout(cr, label, max_width, font_size);
    set_color(cr, color);
    cr.move_to(x.round(), y.round());
    show_layout(cr, &layout);
}

#[cfg(test)]
mod tests {
    use super::{
        active_pet_asset_slug, music_note_anchor, pet_rect_local_x, should_flip_pet_asset,
    };
    use crate::mascot::assets::pet_asset_exists;
    use crate::state::{Roamer, RoamerState};

    #[test]
    fn walking_uses_svg_asset_unless_overridden() {
        let mut r = Roamer::new(0.0);
        r.state = RoamerState::Walking;
        r.music_playing = false;
        assert_eq!(active_pet_asset_slug(&r), "crab-walking");
        assert!(pet_asset_exists(active_pet_asset_slug(&r)));

        r.emote_slug = "happy".to_string();
        assert_eq!(active_pet_asset_slug(&r), "happy");
    }

    #[test]
    fn svg_assets_flip_when_moving_right() {
        let mut r = Roamer::new(0.0);
        r.direction = 1;
        assert!(should_flip_pet_asset(&r));

        r.direction = -1;
        assert!(!should_flip_pet_asset(&r));
    }

    #[test]
    fn built_in_states_map_to_existing_svg_assets() {
        let mut r = Roamer::new(0.0);
        for state in [
            RoamerState::Walking,
            RoamerState::Idle,
            RoamerState::Jumping,
            RoamerState::Sleeping,
            RoamerState::Thinking,
            RoamerState::Looping,
            RoamerState::Hover,
            RoamerState::Speaking,
            RoamerState::Streaming,
            RoamerState::Done,
        ] {
            r.state = state;
            r.music_playing = false;
            r.emote_slug.clear();
            let slug = active_pet_asset_slug(&r);
            assert!(
                pet_asset_exists(slug),
                "missing SVG asset for {state:?}: {slug}"
            );
        }

        r.state = RoamerState::Walking;
        r.emote_slug.clear();
        r.music_playing = true;
        assert_eq!(active_pet_asset_slug(&r), "crab-walking");
        assert!(pet_asset_exists("music-overlay"));
    }

    #[test]
    fn music_notes_anchor_lower_for_sleeping_pose() {
        let standing = music_note_anchor("crab-walking", 0);
        let sleeping = music_note_anchor("sleeping", 0);

        assert!(sleeping.1 > standing.1);
    }

    #[test]
    fn music_notes_follow_happy_bounce() {
        let low = music_note_anchor("happy", 0);
        let high = music_note_anchor("happy", 10);

        assert!(high.1 < low.1);
    }

    #[test]
    fn flipped_pet_rect_keeps_centered_note_centered() {
        let unflipped = pet_rect_local_x(1.0, 13.0, false);
        let flipped = pet_rect_local_x(1.0, 13.0, true);

        assert!((unflipped - flipped).abs() < 0.001);
    }

    #[test]
    fn built_in_states_do_not_use_the_peeking_platform_asset() {
        let mut r = Roamer::new(0.0);
        for state in [
            RoamerState::Walking,
            RoamerState::Idle,
            RoamerState::Jumping,
            RoamerState::Sleeping,
            RoamerState::Thinking,
            RoamerState::Looping,
            RoamerState::Hover,
            RoamerState::Speaking,
            RoamerState::Streaming,
            RoamerState::Done,
        ] {
            r.state = state;
            r.music_playing = false;
            r.emote_slug.clear();
            assert_ne!(active_pet_asset_slug(&r), "peeking");
        }
    }
}

fn draw_speech_frame(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64) {
    fill_rounded_rect(cr, x, y, w, h, BUBBLE_RADIUS, UI_BG);
    stroke_rounded_rect(cr, x, y, w, h, BUBBLE_RADIUS, 1.5, ROAMER_COLOR);
}

fn draw_speech_control(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, label: &str) {
    fill_rounded_rect(cr, x, y, w, h, CONTROL_RADIUS, UI_BG);
    stroke_rounded_rect(cr, x, y, w, h, CONTROL_RADIUS, 1.0, ROAMER_COLOR);
    draw_ascii_label(cr, label, x + 6.0, y + 2.0, w - 8.0, 8, UI_TEXT);
}

fn active_pet_asset_slug(r: &Roamer) -> &str {
    if !r.emote_slug.is_empty() {
        return r.emote_slug.as_str();
    }

    match r.state {
        RoamerState::Walking => "crab-walking",
        RoamerState::Idle => "idle-living",
        RoamerState::Jumping => "happy",
        RoamerState::Sleeping => "sleeping",
        RoamerState::Thinking => "working-thinking",
        RoamerState::Looping => "working-tool-calling",
        RoamerState::Hover => "waving",
        RoamerState::Speaking => "smile",
        RoamerState::Streaming => "working-typing",
        RoamerState::Done => "happy",
    }
}

fn should_flip_pet_asset(r: &Roamer) -> bool {
    r.direction == 1
}

fn music_note_anchor(slug: &str, phase: usize) -> (f64, f64) {
    let phase = phase as f64;
    let standing_y = 5.0;
    match slug {
        "sleeping" => (7.5, 9.0),
        "happy" => (7.5, standing_y + happy_bounce_y(phase)),
        "crab-walking" => (7.5, standing_y + walking_body_bob_y(phase)),
        "idle-living" => (7.5, standing_y + idle_body_offset_y(phase)),
        _ => (7.5, standing_y),
    }
}

fn walking_body_bob_y(phase: f64) -> f64 {
    let frame = phase.rem_euclid(20.0);
    if frame < 5.0 {
        1.0 - frame / 5.0
    } else if frame < 10.0 {
        (frame - 5.0) / 5.0
    } else if frame < 15.0 {
        1.0 - (frame - 10.0) / 5.0
    } else {
        (frame - 15.0) / 5.0
    }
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

fn idle_body_offset_y(phase: f64) -> f64 {
    let frame = phase.rem_euclid(320.0);
    let pct = frame * 100.0 / 320.0;
    if (60.0..=75.0).contains(&pct) {
        -1.0
    } else {
        0.0
    }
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

fn pet_rect_local_x(pet_x: f64, pet_w: f64, flip: bool) -> f64 {
    if flip {
        PET_VIEWBOX_X + PET_VIEWBOX_W - pet_x - pet_w
    } else {
        pet_x - PET_VIEWBOX_X
    }
}

fn draw_music_notes(
    cr: &cairo::Context,
    slug: &str,
    phase: usize,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    flip: bool,
) {
    let (anchor_x, anchor_y) = music_note_anchor(slug, phase);
    let notes = [
        (-8.0, -1.0, 0.0, MUSIC_NOTE),
        (7.0, -3.0, 10.0, MUSIC_NOTE_ALT),
        (0.0, -7.0, 20.0, MUSIC_NOTE),
    ];

    for (offset_x, offset_y, delay, color) in notes {
        let (rise, scale, alpha) = music_note_motion(phase as f64, delay);
        if alpha <= 0.0 {
            continue;
        }
        draw_music_note(
            cr,
            x,
            y,
            width,
            height,
            flip,
            anchor_x + offset_x + rise * 0.25,
            anchor_y + offset_y - rise,
            scale,
            (color.0, color.1, color.2, alpha),
        );
    }
}

fn music_note_motion(phase: f64, delay: f64) -> (f64, f64, f64) {
    let local = (phase - delay).rem_euclid(30.0) / 30.0;
    let alpha = if local < 0.15 {
        local / 0.15 * 0.9
    } else if local < 0.85 {
        0.9 * (1.0 - (local - 0.15) / 0.70)
    } else {
        0.0
    };
    let rise = 7.0 * local;
    let scale = 0.7 + 0.3 * local;
    (rise, scale, alpha)
}

#[allow(clippy::too_many_arguments)]
fn draw_music_note(
    cr: &cairo::Context,
    base_x: f64,
    base_y: f64,
    width: f64,
    height: f64,
    flip: bool,
    pet_x: f64,
    pet_y: f64,
    scale: f64,
    color: Color,
) {
    draw_pet_rect(
        cr,
        base_x,
        base_y,
        width,
        height,
        flip,
        pet_x,
        pet_y,
        1.0 * scale,
        4.0 * scale,
        color,
    );
    draw_pet_rect(
        cr,
        base_x,
        base_y,
        width,
        height,
        flip,
        pet_x + 1.0 * scale,
        pet_y,
        2.0 * scale,
        1.0 * scale,
        color,
    );
    draw_pet_rect(
        cr,
        base_x,
        base_y,
        width,
        height,
        flip,
        pet_x + 2.0 * scale,
        pet_y + 1.0 * scale,
        1.0 * scale,
        1.0 * scale,
        color,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_pet_rect(
    cr: &cairo::Context,
    base_x: f64,
    base_y: f64,
    width: f64,
    height: f64,
    flip: bool,
    pet_x: f64,
    pet_y: f64,
    pet_w: f64,
    pet_h: f64,
    color: Color,
) {
    let scale = (width / PET_VIEWBOX_W).min(height / PET_VIEWBOX_H);
    let local_x = pet_rect_local_x(pet_x, pet_w, flip) * scale;
    let local_y = (pet_y - PET_VIEWBOX_Y) * scale;

    set_color(cr, color);
    cr.rectangle(
        (base_x + local_x).round(),
        (base_y + local_y).round(),
        (pet_w * scale).round().max(1.0),
        (pet_h * scale).round().max(1.0),
    );
    let _ = cr.fill();
}

pub fn roamer_draw(cr: &cairo::Context, r: &Roamer, screen_width: i32) {
    let base_x = r.x;
    let base_y = r.y + r.jump_y;
    let flip = should_flip_pet_asset(r);
    let asset_w = CHAR_W as f64;
    let asset_h = CHAR_H as f64;
    let slug = active_pet_asset_slug(r);
    let idle_tick = if r.state == RoamerState::Idle && r.emote_slug.is_empty() {
        r.state_timer
    } else {
        r.tick
    };
    let sleeping_tick = if r.state == RoamerState::Sleeping && r.emote_slug.is_empty() {
        r.state_timer
    } else {
        r.tick
    };
    let walking_phase = r.tick as usize;
    let idle_phase = idle_tick as usize;
    let happy_phase = r.tick as usize;
    let sleeping_phase = sleeping_tick as usize;
    let thinking_phase = r.tick as usize;
    let asset_drawn = match slug {
        "crab-walking" => draw_animated_pet_asset(
            cr,
            AnimatedPetAsset::Walking,
            walking_phase,
            base_x,
            base_y,
            asset_w,
            asset_h,
            flip,
        ),
        "idle-living" => draw_animated_pet_asset(
            cr,
            AnimatedPetAsset::Idle,
            idle_phase,
            base_x,
            base_y,
            asset_w,
            asset_h,
            flip,
        ),
        "happy" => draw_animated_pet_asset(
            cr,
            AnimatedPetAsset::Happy,
            happy_phase,
            base_x,
            base_y,
            asset_w,
            asset_h,
            flip,
        ),
        "sleeping" => draw_animated_pet_asset(
            cr,
            AnimatedPetAsset::Sleeping,
            sleeping_phase,
            base_x,
            base_y,
            asset_w,
            asset_h,
            flip,
        ),
        "working-thinking" => draw_animated_pet_asset(
            cr,
            AnimatedPetAsset::Thinking,
            thinking_phase,
            base_x,
            base_y,
            asset_w,
            asset_h,
            flip,
        ),
        _ => draw_pet_asset_at_phase(
            cr,
            slug,
            r.tick as usize,
            base_x,
            base_y,
            asset_w,
            asset_h,
            flip,
        ),
    };
    if !asset_drawn && slug != "static-base" {
        draw_pet_asset(cr, "static-base", base_x, base_y, asset_w, asset_h, flip);
    }
    if r.music_playing && r.emote_slug.is_empty() {
        draw_music_notes(
            cr,
            slug,
            r.tick as usize,
            base_x,
            base_y,
            asset_w,
            asset_h,
            flip,
        );
    }

    // Draw speech bubble if active
    let mut speech = SpeechLayout::default();
    super::bubble::roamer_get_speech_layout(cr, r, screen_width, &mut speech);

    if speech.active {
        let bx = speech.bubble_x;
        let by = speech.bubble_y;
        let bubble_w = speech.bubble_w;
        let bubble_h = speech.bubble_h;

        draw_speech_frame(cr, bx, by, bubble_w, bubble_h);

        draw_wrapped_text(
            cr,
            &r.speech_text,
            speech.text_x,
            speech.text_y,
            speech.text_w,
        );

        draw_speech_control(
            cr,
            speech.continue_x,
            speech.continue_y,
            speech.continue_w,
            speech.continue_h,
            ">",
        );

        draw_speech_control(
            cr,
            speech.close_x,
            speech.close_y,
            speech.close_w,
            speech.close_h,
            "X",
        );
    }
}
