pub mod bubble;
pub mod canvas;
pub mod text;

#[derive(Clone, Copy, Debug, Default)]
pub struct SpeechLayout {
    pub active: bool,
    pub bubble_x: f64,
    pub bubble_y: f64,
    pub bubble_w: f64,
    pub bubble_h: f64,
    pub text_x: f64,
    pub text_y: f64,
    pub text_w: f64,
    pub line_h: f64,
    pub close_x: f64,
    pub close_y: f64,
    pub close_w: f64,
    pub close_h: f64,
    pub continue_x: f64,
    pub continue_y: f64,
    pub continue_w: f64,
    pub continue_h: f64,
}
