pub mod behavior;
pub mod transition;

pub const TARGET_FPS: u32 = 20;
pub const FRAME_US: u32 = 1_000_000 / TARGET_FPS;
pub const WIN_HEIGHT: i32 = 240;
pub const SPRITE_SCALE: i32 = 3;
pub const CHAR_W: i32 = 24 * SPRITE_SCALE;
pub const CHAR_H: i32 = 24 * SPRITE_SCALE;
pub const SPEECH_SECONDS: i32 = 30;
pub const SPEECH_TIMER: i32 = (TARGET_FPS as i32) * SPEECH_SECONDS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoamerState {
    Walking,
    Idle,
    Looking,
    Jumping,
    Sleeping,
    Sitting,
    Thinking,
    Done,
    Looping,
    Hover,
    Speaking,
    Streaming,
}

#[derive(Debug)]
pub struct Roamer {
    // position & motion
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub direction: i32, // +1 right, -1 left

    // animation
    pub walk_cycle: f64,
    pub tick: i32,

    // state machine
    pub state: RoamerState,
    pub state_timer: i32,
    pub state_duration: i32,

    // jump
    pub jump_vy: f64,
    pub jump_y: f64,

    // blink
    pub blink_timer: i32,
    pub is_blinking: bool,

    // sleep z animation
    pub sleep_z_frame: i32,

    // music notes animation
    pub music_playing: bool,

    // speech bubble
    pub speech_text: String,
    pub speech_active: bool,
    pub speech_timer: i32,

    // optional asset-backed mascot emote
    pub emote_slug: String,
    pub emote_timer: i32,
}

impl Roamer {
    pub fn new(ground_y: f64) -> Self {
        let mut r = Self {
            x: 200.0,
            y: ground_y,
            vx: 1.5,
            direction: 1,
            walk_cycle: 0.0,
            tick: 0,
            state: RoamerState::Walking,
            state_timer: 0,
            state_duration: 0,
            jump_vy: 0.0,
            jump_y: 0.0,
            blink_timer: 0,
            is_blinking: false,
            sleep_z_frame: 0,
            music_playing: false,
            speech_text: String::new(),
            speech_active: false,
            speech_timer: 0,
            emote_slug: String::new(),
            emote_timer: 0,
        };
        // Set initial random blink timer
        r.blink_timer = r.rand_range(80, 200);
        r
    }

    // Helper for random ranges
    pub fn rand_range(&self, lo: i32, hi: i32) -> i32 {
        use rand::Rng;
        rand::thread_rng().gen_range(lo..=hi)
    }

    pub fn rand_double(&self) -> f64 {
        rand::random::<f64>()
    }
}
