use crate::drawing::SpeechLayout;
use crate::drawing::text::{create_text_layout, draw_wrapped_text};
use crate::mascot::{
    PALETTE, SPR_BLINK, SPR_DONE, SPR_H, SPR_IDLE, SPR_JUMP, SPR_LOADING1, SPR_LOADING2,
    SPR_LOADING3, SPR_MUSIC1, SPR_MUSIC2, SPR_SIT, SPR_SLEEP, SPR_THINKING, SPR_TYPING1,
    SPR_TYPING2, SPR_TYPING3, SPR_TYPING4, SPR_W, SPR_WALK1, SPR_WALK2, SpriteFrame,
};
use crate::state::{Roamer, RoamerState};
use pangocairo::functions::show_layout;

const PX: f64 = 3.0; // scale size of sprite pixel

fn draw_sprite(cr: &cairo::Context, sprite: &SpriteFrame, x: f64, y: f64, flip: bool) {
    for (row, sprite_row) in sprite.iter().enumerate() {
        for (col, &pixel) in sprite_row.iter().enumerate() {
            let ci = pixel as usize;
            if ci == 0 {
                continue; // transparent
            }

            if ci < PALETTE.len() {
                let color = &PALETTE[ci];
                cr.set_source_rgba(color.r, color.g, color.b, color.a);
            }

            let px = if flip {
                x + (SPR_W - 1 - col) as f64 * PX
            } else {
                x + col as f64 * PX
            };
            let py = y + row as f64 * PX;
            cr.rectangle(px, py, PX, PX);
            let _ = cr.fill();
        }
    }
}

const GLYPH_Z: [[u8; 5]; 5] = [
    [1, 1, 1, 1, 1],
    [0, 0, 0, 1, 0],
    [0, 0, 1, 0, 0],
    [0, 1, 0, 0, 0],
    [1, 1, 1, 1, 1],
];

fn draw_z(cr: &cairo::Context, x: f64, y: f64, size: f64) {
    let color = &PALETTE[12]; // CC color for sleep Zs
    cr.set_source_rgba(color.r, color.g, color.b, color.a);
    for (row, glyph_row) in GLYPH_Z.iter().enumerate() {
        for (col, &pixel) in glyph_row.iter().enumerate() {
            if pixel == 0 {
                continue;
            }
            cr.rectangle(x + col as f64 * size, y + row as f64 * size, size, size);
            let _ = cr.fill();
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
    let color = &PALETTE[12];
    cr.set_source_rgba(color.r, color.g, color.b, color.a);

    // Dot 1 (small)
    cr.rectangle(base_x + 20.0, base_y - 2.0 + float_y * 0.5, 2.0, 2.0);
    let _ = cr.fill();

    // Dot 2 (medium)
    cr.rectangle(base_x + 24.0, base_y - 8.0 + float_y, 3.0, 3.0);
    let _ = cr.fill();

    // Dot 3 (big thought cloud)
    cr.rectangle(base_x + 30.0, base_y - 16.0 + float_y * 1.5, 5.0, 4.0);
    let _ = cr.fill();
}

fn draw_sparkles(cr: &cairo::Context, r: &Roamer, base_x: f64, base_y: f64) {
    let t = r.tick;
    cr.set_source_rgba(1.0, 0.9, 0.5, 0.8);

    // Sparkle 1
    let x1 = base_x + 8.0 + (t as f64 * 0.15).sin() * 3.0;
    let y1 = base_y - 4.0 - (t % 20) as f64 * 0.8;
    cr.rectangle(x1, y1, 2.0, 2.0);
    let _ = cr.fill();

    // Sparkle 2
    let x2 = base_x + 36.0 + (t as f64 * 0.1).cos() * 3.0;
    let y2 = base_y - 12.0 - ((t + 10) % 20) as f64 * 0.8;
    cr.rectangle(x2, y2, 2.0, 2.0);
    let _ = cr.fill();
}

fn draw_data_particles(cr: &cairo::Context, r: &Roamer, base_x: f64, base_y: f64) {
    let t = r.tick;
    let color = &PALETTE[6]; // C6 blue data color

    let bits = [(0, -2.0), (7, 6.0), (13, 14.0), (19, 20.0), (25, 10.0)];

    for &(phase, dx) in bits.iter() {
        let age = (t + phase) % 30;
        let frac = age as f64 / 30.0;
        let alpha = if frac < 0.15 { frac / 0.15 } else { 1.0 - frac };
        if alpha <= 0.0 {
            continue;
        }
        let px = base_x + dx + ((t + phase) as f64 * 0.2).sin() * 3.0;
        let py = base_y - frac * 30.0;
        cr.set_source_rgba(color.r, color.g, color.b, alpha * 0.85);
        cr.rectangle(px, py, 2.0, 2.0);
        let _ = cr.fill();
    }
}

fn draw_shadow(cr: &cairo::Context, x: f64, y: f64, jump_y: f64) {
    let mut alpha = 0.12 - jump_y.abs() * 0.001;
    if alpha < 0.03 {
        alpha = 0.03;
    }
    cr.set_source_rgba(0.0, 0.0, 0.0, alpha);

    let shadow_y = y + (SPR_H as f64) * PX + 1.0;
    let cx = x + ((SPR_W as f64) * PX) / 2.0;

    // 3-row shadow
    cr.rectangle(cx - 6.0 * PX, shadow_y, 12.0 * PX, PX);
    let _ = cr.fill();
    cr.set_source_rgba(0.0, 0.0, 0.0, alpha * 0.5);
    cr.rectangle(cx - 5.0 * PX, shadow_y + PX, 10.0 * PX, PX);
    let _ = cr.fill();
}

fn rounded_rect(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    cr.arc(
        x + r,
        y + h - r,
        r,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
    );
    cr.arc(
        x + r,
        y + r,
        r,
        std::f64::consts::PI,
        3.0 * std::f64::consts::FRAC_PI_2,
    );
    cr.close_path();
}

fn draw_button_label(cr: &cairo::Context, label: &str, x: f64, y: f64) {
    let layout = create_text_layout(cr, label, 90.0, 10);
    cr.set_source_rgb(0.08, 0.12, 0.20);
    cr.move_to(x, y);
    show_layout(cr, &layout);
}

pub fn roamer_draw(cr: &cairo::Context, r: &Roamer, screen_width: i32) {
    let base_x = r.x;
    let base_y = r.y + r.jump_y;
    let flip = r.direction == -1;

    // Draw shadow
    draw_shadow(cr, r.x, r.y, r.jump_y);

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
        RoamerState::Idle | RoamerState::Looking | RoamerState::Hover | RoamerState::Speaking => {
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
                draw_sleep_zs(cr, r, base_x, base_y);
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
            draw_thought_dots(cr, r, base_x, base_y);
            &SPR_THINKING
        }
        RoamerState::Done => {
            draw_sparkles(cr, r, base_x, base_y);
            &SPR_DONE
        }
        RoamerState::Streaming => {
            let idx = (r.tick / 3) % 4;
            draw_data_particles(cr, r, base_x, base_y);
            match idx {
                0 => &SPR_TYPING1,
                1 => &SPR_TYPING2,
                2 => &SPR_TYPING3,
                _ => &SPR_TYPING4,
            }
        }
    };

    draw_sprite(cr, sprite, base_x, base_y, flip);

    // Draw speech bubble if active
    let mut speech = SpeechLayout::default();
    super::bubble::roamer_get_speech_layout(cr, r, screen_width, &mut speech);

    if speech.active {
        let bx = speech.bubble_x;
        let by = speech.bubble_y;
        let bubble_w = speech.bubble_w;
        let bubble_h = speech.bubble_h;

        // Background bubble (translucent dark blue/grey)
        cr.set_source_rgba(0.08, 0.12, 0.20, 0.85);
        rounded_rect(cr, bx, by, bubble_w, bubble_h, 6.0);
        let _ = cr.fill();

        // White border
        cr.set_source_rgba(0.82, 0.94, 0.90, 0.9);
        cr.set_line_width(1.5);
        rounded_rect(cr, bx, by, bubble_w, bubble_h, 6.0);
        let _ = cr.stroke();

        // Triangle tail pointing to pet's head
        cr.set_source_rgba(0.08, 0.12, 0.20, 0.85);
        let pet_head_x = base_x + ((SPR_W as f64) * PX) / 2.0;
        cr.move_to(pet_head_x - 4.0, by + bubble_h);
        cr.line_to(pet_head_x, by + bubble_h + 6.0);
        cr.line_to(pet_head_x + 4.0, by + bubble_h);
        cr.close_path();
        let _ = cr.fill();

        // Draw tail border
        cr.set_source_rgba(0.82, 0.94, 0.90, 0.9);
        cr.move_to(pet_head_x - 4.0, by + bubble_h);
        cr.line_to(pet_head_x, by + bubble_h + 6.0);
        cr.line_to(pet_head_x + 4.0, by + bubble_h);
        let _ = cr.stroke();

        // Draw wrapped speech text
        draw_wrapped_text(
            cr,
            &r.speech_text,
            speech.text_x,
            speech.text_y,
            speech.text_w,
        );

        // Continue button background
        cr.set_source_rgba(0.82, 0.94, 0.90, 0.95);
        rounded_rect(
            cr,
            speech.continue_x,
            speech.continue_y,
            speech.continue_w,
            speech.continue_h,
            5.0,
        );
        let _ = cr.fill();

        // Continue button text
        draw_button_label(
            cr,
            "Continue",
            speech.continue_x + 11.0,
            speech.continue_y + 4.0,
        );

        // Close button background
        cr.set_source_rgba(0.08, 0.12, 0.20, 0.95);
        rounded_rect(
            cr,
            speech.close_x,
            speech.close_y,
            speech.close_w,
            speech.close_h,
            4.0,
        );
        let _ = cr.fill();

        // Close button "X"
        cr.set_source_rgba(0.82, 0.94, 0.90, 0.95);
        cr.set_line_width(1.5);
        cr.move_to(speech.close_x + 4.0, speech.close_y + 4.0);
        cr.line_to(
            speech.close_x + speech.close_w - 4.0,
            speech.close_y + speech.close_h - 4.0,
        );
        cr.move_to(speech.close_x + speech.close_w - 4.0, speech.close_y + 4.0);
        cr.line_to(speech.close_x + 4.0, speech.close_y + speech.close_h - 4.0);
        let _ = cr.stroke();
    }
}
