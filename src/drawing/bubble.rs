use crate::drawing::SpeechLayout;
use crate::drawing::text::get_wrapped_text_dimensions;
use crate::state::{CHAR_W, Roamer};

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

    let mut max_text_w = 340.0;
    if screen_width > 0 {
        max_text_w = (screen_width as f64) - 80.0;
        max_text_w = max_text_w.clamp(260.0, 680.0);
    }

    let (text_w, text_h) = get_wrapped_text_dimensions(cr, &r.speech_text, max_text_w);

    let pad_x = 18.0;
    let top_chrome_h = 24.0;
    let button_h = 22.0;
    let controls_h = button_h + 14.0;

    let mut bubble_w = text_w + pad_x * 2.0;
    if bubble_w < 236.0 {
        bubble_w = 236.0;
    }
    if bubble_w > max_text_w + pad_x * 2.0 {
        bubble_w = max_text_w + pad_x * 2.0;
    }

    let mut bubble_h = top_chrome_h + text_h + 18.0 + controls_h;
    if bubble_h < 96.0 {
        bubble_h = 96.0;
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
    layout.text_x = bx + pad_x;
    layout.text_y = by + top_chrome_h + 10.0;
    layout.text_w = bubble_w - pad_x * 2.0;
    layout.line_h = 0.0;
    layout.close_w = 22.0;
    layout.close_h = 16.0;
    layout.close_x = bx + bubble_w - layout.close_w - 7.0;
    layout.close_y = by + 5.0;
    layout.continue_w = 108.0;
    layout.continue_h = button_h;
    layout.continue_x = bx + bubble_w - layout.continue_w - 10.0;
    layout.continue_y = by + bubble_h - layout.continue_h - 10.0;
}
