use crate::drawing::SpeechLayout;
use crate::drawing::text::{create_text_layout, draw_wrapped_text};
use crate::mascot::{
    PALETTE, SPR_BLINK, SPR_DONE, SPR_H, SPR_IDLE, SPR_JUMP, SPR_LOADING1, SPR_LOADING2,
    SPR_LOADING3, SPR_MUSIC1, SPR_MUSIC2, SPR_SIT, SPR_SLEEP, SPR_THINKING, SPR_TYPING1,
    SPR_TYPING2, SPR_TYPING3, SPR_TYPING4, SPR_W, SPR_WALK1, SPR_WALK2, SpriteFrame,
    draw_pet_asset,
};
use crate::state::{CHAR_H, CHAR_W, Roamer, RoamerState, SPRITE_SCALE};
use pangocairo::functions::show_layout;

const PX: f64 = SPRITE_SCALE as f64;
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

fn sprite_color(pixel: u8) -> Color {
    match pixel {
        1 => (0.87, 0.53, 0.43, 1.0),
        2 => (0.00, 0.03, 0.03, 1.0),
        3 => (0.22, 0.25, 0.27, 1.0),
        4 => (0.08, 0.11, 0.12, 1.0),
        5 => (0.01, 0.04, 0.07, 1.0),
        6 => UI_CYAN,
        7 => (0.70, 1.00, 0.42, 1.0),
        8 => UI_AMBER,
        9 => UI_MAGENTA,
        10 => UI_TEXT,
        12 => (0.46, 0.62, 0.80, 0.82),
        _ => {
            let color = &PALETTE[pixel as usize];
            (color.r, color.g, color.b, color.a)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::active_pet_asset_slug;
    use crate::mascot::assets::pet_asset_exists;
    use crate::state::{Roamer, RoamerState};

    #[test]
    fn built_in_states_map_to_existing_svg_assets() {
        let mut r = Roamer::new(0.0);
        for state in [
            RoamerState::Walking,
            RoamerState::Idle,
            RoamerState::Looking,
            RoamerState::Jumping,
            RoamerState::Sleeping,
            RoamerState::Sitting,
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
            let slug = active_pet_asset_slug(&r).expect("state should have an SVG asset");
            assert!(
                pet_asset_exists(slug),
                "missing SVG asset for {state:?}: {slug}"
            );
        }

        r.music_playing = true;
        assert_eq!(active_pet_asset_slug(&r), Some("music"));
        assert!(pet_asset_exists("music"));
    }
}

fn draw_sprite_cell_mark(cr: &cairo::Context, pixel: u8, row: usize, col: usize, x: f64, y: f64) {
    match pixel {
        1 => {
            if (row + col) % 2 == 0 {
                fill_rect(cr, x + 1.0, y + 1.0, PX - 2.0, 1.0, (0.84, 1.0, 0.82, 0.28));
            } else {
                fill_rect(
                    cr,
                    x + PX - 2.0,
                    y + PX - 2.0,
                    1.0,
                    1.0,
                    (0.0, 0.13, 0.08, 0.32),
                );
            }
        }
        2 => {
            fill_rect(
                cr,
                x + 1.0,
                y + 1.0,
                PX - 2.0,
                PX - 2.0,
                (0.0, 0.0, 0.0, 0.72),
            );
        }
        6 => {
            fill_rect(cr, x + 1.0, y + 1.0, 1.0, PX - 2.0, (0.90, 1.0, 1.0, 0.55));
            fill_rect(cr, x + 1.0, y + 1.0, PX - 2.0, 1.0, (0.90, 1.0, 1.0, 0.45));
        }
        7 | 8 => {
            fill_rect(
                cr,
                x + 1.0,
                y + (PX / 2.0).floor(),
                PX - 2.0,
                1.0,
                (1.0, 1.0, 1.0, 0.36),
            );
            fill_rect(
                cr,
                x + (PX / 2.0).floor(),
                y + 1.0,
                1.0,
                PX - 2.0,
                (1.0, 1.0, 1.0, 0.28),
            );
        }
        _ => {}
    }
}

fn draw_sprite(cr: &cairo::Context, sprite: &SpriteFrame, x: f64, y: f64, flip: bool) {
    let _ = cr.save();
    cr.set_antialias(cairo::Antialias::None);

    for (row, sprite_row) in sprite.iter().enumerate() {
        for (col, &pixel) in sprite_row.iter().enumerate() {
            let ci = pixel as usize;
            if ci == 0 {
                continue; // transparent
            }

            let px = if flip {
                x + (SPR_W - 1 - col) as f64 * PX
            } else {
                x + col as f64 * PX
            };
            let py = y + row as f64 * PX;
            let color = if ci < PALETTE.len() {
                sprite_color(pixel)
            } else {
                UI_MAGENTA
            };

            fill_rect(cr, px, py, PX, PX, color);
            draw_sprite_cell_mark(cr, pixel, row, col, px, py);
        }
    }

    let _ = cr.restore();
}

const GLYPH_Z: [[u8; 5]; 5] = [
    [1, 1, 1, 1, 1],
    [0, 0, 0, 1, 0],
    [0, 0, 1, 0, 0],
    [0, 1, 0, 0, 0],
    [1, 1, 1, 1, 1],
];

fn draw_z(cr: &cairo::Context, x: f64, y: f64, size: f64) {
    cr.set_antialias(cairo::Antialias::None);
    for (row, glyph_row) in GLYPH_Z.iter().enumerate() {
        for (col, &pixel) in glyph_row.iter().enumerate() {
            if pixel == 0 {
                continue;
            }
            fill_rect(
                cr,
                x + col as f64 * size,
                y + row as f64 * size,
                size,
                size,
                UI_CYAN,
            );
        }
    }
}

fn draw_sleep_zs(cr: &cairo::Context, r: &Roamer, base_x: f64, base_y: f64) {
    let mut count = r.sleep_z_frame + 1;
    if count > 3 {
        count = 3;
    }

    let offsets = [[38.0, -6.0], [48.0, -18.0], [56.0, -30.0]];
    let sizes = [1.0, 2.0, 2.0];
    let float_y = (r.tick as f64 * 0.08).sin() * 2.0;

    for i in 0..count as usize {
        draw_z(
            cr,
            base_x + offsets[i][0],
            base_y + offsets[i][1] + float_y * (i as f64 + 1.0) * 0.5,
            sizes[i],
        );
    }
}

fn draw_thought_dots(cr: &cairo::Context, r: &Roamer, base_x: f64, base_y: f64) {
    let float_y = (r.tick as f64 * 0.1).sin() * 2.0;

    draw_ascii_label(
        cr,
        "???",
        base_x + 9.0 * PX,
        base_y - 6.0 * PX + float_y,
        40.0,
        9,
        UI_AMBER,
    );
    fill_rect(
        cr,
        base_x + 6.0 * PX,
        base_y - PX + float_y * 0.5,
        PX,
        PX,
        UI_CYAN,
    );
    fill_rect(
        cr,
        base_x + 7.0 * PX,
        base_y - 3.0 * PX + float_y,
        PX,
        PX,
        UI_EDGE,
    );
}

fn draw_sparkles(cr: &cairo::Context, r: &Roamer, base_x: f64, base_y: f64) {
    let t = r.tick;
    let x1 = base_x + 8.0 + (t as f64 * 0.15).sin() * 3.0;
    let y1 = base_y - 4.0 - (t % 20) as f64 * 0.8;
    let x2 = base_x + 36.0 + (t as f64 * 0.1).cos() * 3.0;
    let y2 = base_y - 12.0 - ((t + 10) % 20) as f64 * 0.8;

    draw_ascii_label(cr, "*", x1, y1, 14.0, 9, UI_AMBER);
    draw_ascii_label(cr, "+", x2, y2, 14.0, 9, UI_CYAN);
}

fn draw_data_particles(cr: &cairo::Context, r: &Roamer, base_x: f64, base_y: f64) {
    let t = r.tick;
    let bits = [
        (0, -2.0, "1"),
        (7, 6.0, "0"),
        (13, 14.0, ">"),
        (19, 20.0, "1"),
        (25, 10.0, "_"),
    ];

    for &(phase, dx, glyph) in bits.iter() {
        let age = (t + phase) % 30;
        let frac = age as f64 / 30.0;
        let alpha = if frac < 0.15 { frac / 0.15 } else { 1.0 - frac };
        if alpha <= 0.0 {
            continue;
        }
        let px = base_x + dx + ((t + phase) as f64 * 0.2).sin() * 3.0;
        let py = base_y - frac * 30.0;
        draw_ascii_label(cr, glyph, px, py, 16.0, 8, (0.26, 0.82, 1.00, alpha * 0.85));
    }
}

fn draw_shadow(cr: &cairo::Context, x: f64, y: f64, jump_y: f64) {
    let mut alpha = 0.12 - jump_y.abs() * 0.001;
    if alpha < 0.03 {
        alpha = 0.03;
    }
    let shadow_y = y + (SPR_H as f64) * PX + 1.0;
    let cx = x + ((SPR_W as f64) * PX) / 2.0;

    fill_rect(
        cr,
        cx - 7.0 * PX,
        shadow_y,
        14.0 * PX,
        PX,
        (0.0, 0.0, 0.0, alpha),
    );
    fill_rect(
        cr,
        cx - 5.0 * PX,
        shadow_y + PX,
        10.0 * PX,
        PX,
        (0.0, 0.0, 0.0, alpha * 0.5),
    );
    fill_rect(
        cr,
        cx - 3.0 * PX,
        shadow_y + PX * 2.0,
        6.0 * PX,
        1.0,
        (0.54, 1.0, 0.73, alpha * 0.35),
    );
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

fn active_pet_asset_slug(r: &Roamer) -> Option<&str> {
    if !r.emote_slug.is_empty() {
        return Some(r.emote_slug.as_str());
    }

    if r.music_playing {
        return Some("music");
    }

    match r.state {
        RoamerState::Walking => Some("crab-walking"),
        RoamerState::Idle => Some("idle-living"),
        RoamerState::Looking => Some("peeking"),
        RoamerState::Jumping => Some("happy"),
        RoamerState::Sleeping => Some("sleeping"),
        RoamerState::Sitting => Some("static-base"),
        RoamerState::Thinking => Some("working-thinking"),
        RoamerState::Looping => Some("working-tool-calling"),
        RoamerState::Hover => Some("waving"),
        RoamerState::Speaking => Some("smile"),
        RoamerState::Streaming => Some("working-typing"),
        RoamerState::Done => Some("happy"),
    }
}

pub fn roamer_draw(cr: &cairo::Context, r: &Roamer, screen_width: i32) {
    let base_x = r.x;
    let base_y = r.y + r.jump_y;
    let flip = r.direction == -1;
    let asset_w = CHAR_W as f64;
    let asset_h = CHAR_H as f64;
    let asset_drawn = active_pet_asset_slug(r)
        .map(|slug| draw_pet_asset(cr, slug, base_x, base_y, asset_w, asset_h, flip))
        .unwrap_or(false);

    if !asset_drawn {
        let sprite_y = base_y + (CHAR_H as f64) - (SPR_H as f64) * PX;

        // Draw shadow
        draw_shadow(
            cr,
            r.x,
            r.y + (CHAR_H as f64) - (SPR_H as f64) * PX,
            r.jump_y,
        );

        // Pick sprite frame
        let sprite = match r.state {
            RoamerState::Walking => {
                if r.music_playing {
                    if (r.tick / 8) % 2 == 0 {
                        &SPR_MUSIC1
                    } else {
                        &SPR_MUSIC2
                    }
                } else {
                    if (r.tick / 8) % 2 == 0 {
                        &SPR_WALK1
                    } else {
                        &SPR_WALK2
                    }
                }
            }
            RoamerState::Looping => {
                let idx = (r.tick / 6) % 3;
                if idx == 0 {
                    &SPR_LOADING1
                } else if idx == 1 {
                    &SPR_LOADING2
                } else {
                    &SPR_LOADING3
                }
            }
            RoamerState::Idle
            | RoamerState::Looking
            | RoamerState::Hover
            | RoamerState::Speaking => {
                if r.music_playing {
                    if (r.tick / 8) % 2 == 0 {
                        &SPR_MUSIC1
                    } else {
                        &SPR_MUSIC2
                    }
                } else {
                    if r.is_blinking { &SPR_BLINK } else { &SPR_IDLE }
                }
            }
            RoamerState::Jumping => &SPR_JUMP,
            RoamerState::Sleeping => {
                if r.music_playing {
                    if (r.tick / 8) % 2 == 0 {
                        &SPR_MUSIC1
                    } else {
                        &SPR_MUSIC2
                    }
                } else {
                    draw_sleep_zs(cr, r, base_x, sprite_y);
                    &SPR_SLEEP
                }
            }
            RoamerState::Sitting => {
                if r.music_playing {
                    if (r.tick / 8) % 2 == 0 {
                        &SPR_MUSIC1
                    } else {
                        &SPR_MUSIC2
                    }
                } else {
                    if r.is_blinking { &SPR_BLINK } else { &SPR_SIT }
                }
            }
            RoamerState::Thinking => {
                draw_thought_dots(cr, r, base_x, sprite_y);
                &SPR_THINKING
            }
            RoamerState::Done => {
                draw_sparkles(cr, r, base_x, sprite_y);
                &SPR_DONE
            }
            RoamerState::Streaming => {
                let idx = (r.tick / 3) % 4;
                draw_data_particles(cr, r, base_x, sprite_y);
                match idx {
                    0 => &SPR_TYPING1,
                    1 => &SPR_TYPING2,
                    2 => &SPR_TYPING3,
                    _ => &SPR_TYPING4,
                }
            }
        };

        draw_sprite(cr, sprite, base_x, sprite_y, flip);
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
