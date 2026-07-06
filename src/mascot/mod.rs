pub mod assets;
pub mod frames;

pub use assets::{draw_pet_asset, normalize_emote_slug};
pub use frames::{
    SPR_BLINK, SPR_CODING, SPR_DONE, SPR_IDLE, SPR_JUMP, SPR_LOADING1, SPR_LOADING2, SPR_LOADING3,
    SPR_MUSIC1, SPR_MUSIC2, SPR_SIT, SPR_SLEEP, SPR_THINKING, SPR_TYPING1, SPR_TYPING2,
    SPR_TYPING3, SPR_TYPING4, SPR_WALK1, SPR_WALK2,
};
pub use frames::{SPR_H, SPR_W, SpriteFrame};

#[derive(Clone, Copy, Debug)]
pub struct Rgba {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

pub const PALETTE_SIZE: usize = 13;

pub const PALETTE: [Rgba; PALETTE_SIZE] = [
    Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    }, // C_ (0) = transparent
    Rgba {
        r: 0.87,
        g: 0.53,
        b: 0.43,
        a: 1.0,
    }, // C1 (1) = body #DE886D
    Rgba {
        r: 0.10,
        g: 0.10,
        b: 0.10,
        a: 1.0,
    }, // C2 (2) = eyes/outline #1A1A1A
    Rgba {
        r: 0.27,
        g: 0.27,
        b: 0.27,
        a: 1.0,
    }, // C3 (3) = laptop grey #444
    Rgba {
        r: 0.20,
        g: 0.20,
        b: 0.20,
        a: 1.0,
    }, // C4 (4) = screen frame #333
    Rgba {
        r: 0.10,
        g: 0.10,
        b: 0.18,
        a: 1.0,
    }, // C5 (5) = screen bg #1a1a2e
    Rgba {
        r: 0.00,
        g: 0.51,
        b: 0.99,
        a: 1.0,
    }, // C6 (6) = blue brackets #0082FC
    Rgba {
        r: 0.27,
        g: 1.00,
        b: 0.27,
        a: 1.0,
    }, // C7 (7) = green code #44FF44
    Rgba {
        r: 1.00,
        g: 0.84,
        b: 0.00,
        a: 1.0,
    }, // C8 (8) = gold #FFD700
    Rgba {
        r: 0.94,
        g: 0.38,
        b: 0.57,
        a: 1.0,
    }, // C9 (9) = blush #F06292
    Rgba {
        r: 1.00,
        g: 1.00,
        b: 1.00,
        a: 1.0,
    }, // CA (10) = white logo
    Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    }, // CB (11) = unused
    Rgba {
        r: 0.40,
        g: 0.45,
        b: 0.65,
        a: 0.8,
    }, // CC (12) = sleep Z / thought dots
];
