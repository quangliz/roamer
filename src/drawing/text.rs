use pango::FontDescription;
use pangocairo::functions::{create_layout, show_layout};

const MONO_PIXEL_FONT: &str =
    "PxPlus IBM VGA8, Terminus, IBM Plex Mono, DejaVu Sans Mono, monospace";
const SPEECH_FONT_SIZE: i32 = 11;

pub fn create_text_layout(
    cr: &cairo::Context,
    text: &str,
    max_width: f64,
    font_size: i32,
) -> pango::Layout {
    let layout = create_layout(cr);
    let mut font = FontDescription::new();
    font.set_family(MONO_PIXEL_FONT);
    font.set_size(font_size * pango::SCALE);
    font.set_weight(pango::Weight::Medium);
    layout.set_font_description(Some(&font));
    layout.set_text(text);
    layout.set_width((max_width * (pango::SCALE as f64)) as i32);
    layout.set_wrap(pango::WrapMode::Char);
    layout.set_spacing(pango::SCALE);
    layout.set_auto_dir(true);
    layout
}

pub fn get_wrapped_text_dimensions(
    cr: &cairo::Context,
    text: &str,
    max_text_width: f64,
) -> (f64, f64) {
    let layout = create_text_layout(cr, text, max_text_width, SPEECH_FONT_SIZE);
    let (w, h) = layout.pixel_size();
    (w as f64, h as f64)
}

pub fn draw_wrapped_text(cr: &cairo::Context, text: &str, x: f64, y: f64, max_width: f64) {
    let _ = cr.save();
    let layout = create_text_layout(cr, text, max_width, SPEECH_FONT_SIZE);
    cr.set_source_rgb(0.87, 0.53, 0.43);
    cr.move_to(x, y);
    show_layout(cr, &layout);
    let _ = cr.restore();
}
