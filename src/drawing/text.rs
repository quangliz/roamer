use pango::FontDescription;
use pangocairo::functions::{create_layout, show_layout};

pub fn create_text_layout(
    cr: &cairo::Context,
    text: &str,
    max_width: f64,
    font_size: i32,
) -> pango::Layout {
    let layout = create_layout(cr);
    let mut font = FontDescription::new();
    font.set_family("DejaVu Sans Mono, monospace");
    font.set_size(font_size * pango::SCALE);
    font.set_weight(pango::Weight::Normal);
    layout.set_font_description(Some(&font));
    layout.set_text(text);
    layout.set_width((max_width * (pango::SCALE as f64)) as i32);
    layout.set_wrap(pango::WrapMode::Char);
    layout.set_auto_dir(true);
    layout
}

pub fn get_wrapped_text_dimensions(
    cr: &cairo::Context,
    text: &str,
    max_text_width: f64,
) -> (f64, f64) {
    let layout = create_text_layout(cr, text, max_text_width, 12);
    let (w, h) = layout.pixel_size();
    (w as f64, h as f64)
}

pub fn draw_wrapped_text(cr: &cairo::Context, text: &str, x: f64, y: f64, max_width: f64) {
    let _ = cr.save();
    let layout = create_text_layout(cr, text, max_width, 12);
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.move_to(x, y);
    show_layout(cr, &layout);
    let _ = cr.restore();
}
