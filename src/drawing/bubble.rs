use crate::state::{Roamer, CHAR_W};
use crate::drawing::SpeechLayout;
use crate::drawing::text::get_wrapped_text_dimensions;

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

    let mut max_text_w = 350.0;
    if screen_width > 0 {
        max_text_w = (screen_width as f64) - 60.0;
        if max_text_w < 350.0 {
            max_text_w = 350.0;
        }
        if max_text_w > 760.0 {
            max_text_w = 760.0;
        }
    }

    let (text_w, text_h) = get_wrapped_text_dimensions(cr, &r.speech_text, max_text_w);

    let mut bubble_w = text_w + 28.0;
    if bubble_w < 178.0 {
        bubble_w = 178.0;
    }
    if bubble_w > max_text_w + 28.0 {
        bubble_w = max_text_w + 28.0;
    }

    let button_h = 20.0;
    let controls_h = button_h + 10.0;
    let mut bubble_h = text_h + 24.0 + controls_h;
    if bubble_h < 66.0 {
        bubble_h = 66.0;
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

    let mut by = base_y - bubble_h - 10.0;
    if by < 10.0 {
        by = 10.0;
    }

    layout.active = true;
    layout.bubble_x = bx;
    layout.bubble_y = by;
    layout.bubble_w = bubble_w;
    layout.bubble_h = bubble_h;
    layout.text_x = bx + 14.0;
    layout.text_y = by + 18.0;
    layout.text_w = bubble_w - 28.0;
    layout.line_h = 0.0;
    layout.close_w = 16.0;
    layout.close_h = 16.0;
    layout.close_x = bx + bubble_w - layout.close_w - 6.0;
    layout.close_y = by + 6.0;
    layout.continue_w = 88.0;
    layout.continue_h = button_h;
    layout.continue_x = bx + bubble_w - layout.continue_w - 10.0;
    layout.continue_y = by + bubble_h - layout.continue_h - 8.0;
}
