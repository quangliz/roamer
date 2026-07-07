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
    use super::{active_pet_asset_slug, should_flip_pet_asset};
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
        draw_pet_asset_at_phase(
            cr,
            "music-overlay",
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
