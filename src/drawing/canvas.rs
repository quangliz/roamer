use crate::drawing::SpeechLayout;
use crate::drawing::text::{create_text_layout, draw_wrapped_text};
use crate::mascot::{AnimatedPetAsset, draw_animated_pet_asset, draw_pet_asset};
use crate::state::{CHAR_H, CHAR_W, Roamer, RoamerState};
use pangocairo::functions::show_layout;

type Color = (f64, f64, f64, f64);

const UI_BG: Color = (0.015, 0.020, 0.025, 0.92);
const UI_EDGE: Color = (0.54, 1.00, 0.73, 0.96);
const UI_EDGE_DIM: Color = (0.04, 0.34, 0.26, 0.94);
const UI_TEXT: Color = (0.84, 1.00, 0.88, 1.00);
const UI_AMBER: Color = (1.00, 0.74, 0.25, 0.98);
const UI_CYAN: Color = (0.26, 0.82, 1.00, 0.95);
const UI_MAGENTA: Color = (1.00, 0.38, 0.70, 0.92);

fn set_color(cr: &cairo::Context, color: Color) {
    cr.set_source_rgba(color.0, color.1, color.2, color.3);
}

fn fill_rect(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, color: Color) {
    set_color(cr, color);
    cr.rectangle(x.round(), y.round(), w.round(), h.round());
    let _ = cr.fill();
}

fn stroke_rect(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, line_w: f64, color: Color) {
    set_color(cr, color);
    cr.set_line_width(line_w);
    let offset = line_w / 2.0;
    cr.rectangle(
        x.round() + offset,
        y.round() + offset,
        (w - line_w).round(),
        (h - line_w).round(),
    );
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
        assert_eq!(active_pet_asset_slug(&r), "music");
        assert!(pet_asset_exists("music"));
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

fn draw_terminal_field(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64) {
    fill_rect(cr, x + 2.0, y + 2.0, w, h, (0.0, 0.0, 0.0, 0.18));
    fill_rect(cr, x, y, w, h, UI_BG);
    stroke_rect(cr, x, y, w, h, 1.0, UI_EDGE);
    fill_rect(cr, x + 1.0, y + h - 2.0, w - 2.0, 1.0, UI_EDGE_DIM);
}

fn draw_terminal_control(
    cr: &cairo::Context,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    label: &str,
    accent: Color,
) {
    fill_rect(cr, x, y, w, h, UI_BG);
    stroke_rect(cr, x, y, w, h, 1.0, accent);
    draw_ascii_label(cr, label, x + 6.0, y + 2.0, w - 8.0, 8, UI_TEXT);
}

fn active_pet_asset_slug(r: &Roamer) -> &str {
    if !r.emote_slug.is_empty() {
        return r.emote_slug.as_str();
    }

    if r.music_playing {
        return "music";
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
    let walking_phase = r.tick as usize;
    let idle_phase = idle_tick as usize;
    let happy_phase = r.tick as usize;
    let sleeping_phase = r.tick as usize;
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
        _ => draw_pet_asset(cr, slug, base_x, base_y, asset_w, asset_h, flip),
    };
    if !asset_drawn && slug != "static-base" {
        draw_pet_asset(cr, "static-base", base_x, base_y, asset_w, asset_h, flip);
    }

    // Draw speech bubble if active
    let mut speech = SpeechLayout::default();
    super::bubble::roamer_get_speech_layout(cr, r, screen_width, &mut speech);

    if speech.active {
        let bx = speech.bubble_x;
        let by = speech.bubble_y;
        let bubble_w = speech.bubble_w;
        let bubble_h = speech.bubble_h;

        draw_terminal_field(cr, bx, by, bubble_w, bubble_h);
        draw_ascii_label(cr, ">", bx + 8.0, speech.text_y, 12.0, 10, UI_CYAN);

        draw_wrapped_text(
            cr,
            &r.speech_text,
            speech.text_x,
            speech.text_y,
            speech.text_w,
        );

        draw_terminal_control(
            cr,
            speech.continue_x,
            speech.continue_y,
            speech.continue_w,
            speech.continue_h,
            ">",
            UI_AMBER,
        );

        draw_terminal_control(
            cr,
            speech.close_x,
            speech.close_y,
            speech.close_w,
            speech.close_h,
            "X",
            UI_MAGENTA,
        );
    }
}
