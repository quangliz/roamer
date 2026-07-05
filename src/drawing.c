/*
 * drawing.c — Pixel-art sprite rendering for the roamer.
 *
 * Each animation frame is a 16×16 grid of color indices.
 * Pixels are rendered as filled squares scaled to PIXEL_SCALE.
 * Inspired by retro 8-bit desktop pet aesthetics.
 */
#include "drawing.h"
#include <pango/pangocairo.h>

/* ── pixel scale ───────────────────────────────────────────────────── */

#define PX  3   /* each sprite pixel = 3×3 screen pixels */
#define SPR_W 16
#define SPR_H 16

/* ── color palette ─────────────────────────────────────────────────── */

typedef struct { double r, g, b, a; } RGBA;

enum {
    C_ = 0,   /* transparent */
    C1,       /* body main (teal) */
    C2,       /* body dark (shadow) */
    C3,       /* body light (highlight) */
    C4,       /* belly / inner */
    C5,       /* eye white */
    C6,       /* eye pupil (dark) */
    C7,       /* blush / cheek */
    C8,       /* feet */
    C9,       /* outline */
    CA,       /* ear inner */
    CB,       /* mouth */
    CC,       /* sleep Z */
    PALETTE_SIZE
};

static const RGBA palette[PALETTE_SIZE] = {
    [C_] = { 0.0,  0.0,  0.0,  0.0 },  /* transparent */
    [C1] = { 0.30, 0.78, 0.68, 1.0 },  /* body teal */
    [C2] = { 0.20, 0.55, 0.48, 1.0 },  /* body dark */
    [C3] = { 0.50, 0.90, 0.80, 1.0 },  /* body highlight */
    [C4] = { 0.82, 0.94, 0.90, 1.0 },  /* belly cream */
    [C5] = { 1.00, 1.00, 1.00, 1.0 },  /* eye white */
    [C6] = { 0.12, 0.12, 0.18, 1.0 },  /* pupil / outline dark */
    [C7] = { 0.95, 0.55, 0.55, 0.6 },  /* blush */
    [C8] = { 0.22, 0.58, 0.50, 1.0 },  /* feet */
    [C9] = { 0.15, 0.38, 0.33, 1.0 },  /* outline */
    [CA] = { 0.18, 0.50, 0.43, 1.0 },  /* ear inner */
    [CB] = { 0.12, 0.12, 0.18, 1.0 },  /* mouth */
    [CC] = { 0.40, 0.45, 0.65, 0.8 },  /* sleep Z */
};

/* ── sprite frames ─────────────────────────────────────────────────── */
/* 16×16 pixel art, row-major. Each frame is a full sprite.            */

/* Walk frame 1 — left foot forward */
static const unsigned char spr_walk1[SPR_H][SPR_W] = {
    { C_,C_,C_,C_,C_,C9,C9,C_,C_,C9,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,CA,CA,C9,C9,CA,CA,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C9,C9,C_,C_,C9,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_ },
    { C_,C_,C9,C1,C5,C5,C1,C1,C1,C5,C5,C1,C1,C9,C_,C_ },
    { C_,C_,C9,C1,C5,C6,C1,C1,C1,C5,C6,C1,C1,C9,C_,C_ },
    { C_,C_,C9,C7,C1,C1,C1,CB,C1,C1,C1,C7,C1,C9,C_,C_ },
    { C_,C_,C9,C1,C1,C1,CB,C_,CB,C1,C1,C1,C1,C9,C_,C_ },
    { C_,C_,C_,C9,C1,C4,C4,C4,C4,C4,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C4,C4,C4,C4,C4,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C4,C4,C4,C1,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C1,C1,C1,C1,C1,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C2,C9,C_,C9,C2,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C8,C8,C9,C_,C_,C_,C_,C9,C8,C_,C_,C_,C_ },
    { C_,C_,C_,C8,C8,C_,C_,C_,C_,C_,C_,C8,C_,C_,C_,C_ },
};

/* Walk frame 2 — right foot forward */
static const unsigned char spr_walk2[SPR_H][SPR_W] = {
    { C_,C_,C_,C_,C_,C9,C9,C_,C_,C9,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,CA,CA,C9,C9,CA,CA,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C9,C9,C_,C_,C9,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_ },
    { C_,C_,C9,C1,C5,C5,C1,C1,C1,C5,C5,C1,C1,C9,C_,C_ },
    { C_,C_,C9,C1,C5,C6,C1,C1,C1,C5,C6,C1,C1,C9,C_,C_ },
    { C_,C_,C9,C7,C1,C1,C1,CB,C1,C1,C1,C7,C1,C9,C_,C_ },
    { C_,C_,C9,C1,C1,C1,CB,C_,CB,C1,C1,C1,C1,C9,C_,C_ },
    { C_,C_,C_,C9,C1,C4,C4,C4,C4,C4,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C4,C4,C4,C4,C4,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C4,C4,C4,C1,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C1,C1,C1,C1,C1,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C2,C9,C_,C9,C2,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C8,C_,C_,C8,C9,C_,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C8,C_,C_,C_,C_,C8,C8,C_,C_,C_,C_,C_ },
};

/* Idle / standing */
static const unsigned char spr_idle[SPR_H][SPR_W] = {
    { C_,C_,C_,C_,C_,C9,C9,C_,C_,C9,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,CA,CA,C9,C9,CA,CA,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C9,C9,C_,C_,C9,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_ },
    { C_,C_,C9,C1,C5,C5,C1,C1,C1,C5,C5,C1,C1,C9,C_,C_ },
    { C_,C_,C9,C1,C5,C6,C1,C1,C1,C5,C6,C1,C1,C9,C_,C_ },
    { C_,C_,C9,C7,C1,C1,C1,C1,C1,C1,C1,C7,C1,C9,C_,C_ },
    { C_,C_,C9,C1,C1,C1,CB,C_,CB,C1,C1,C1,C1,C9,C_,C_ },
    { C_,C_,C_,C9,C1,C4,C4,C4,C4,C4,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C4,C4,C4,C4,C4,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C4,C4,C4,C1,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C1,C1,C1,C1,C1,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C2,C9,C_,C9,C2,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C8,C8,C_,C8,C8,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C8,C8,C_,C8,C8,C_,C_,C_,C_,C_,C_ },
};

/* Blink frame — same as idle but eyes closed */
static const unsigned char spr_blink[SPR_H][SPR_W] = {
    { C_,C_,C_,C_,C_,C9,C9,C_,C_,C9,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,CA,CA,C9,C9,CA,CA,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C9,C9,C_,C_,C9,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_ },
    { C_,C_,C9,C1,C1,C1,C1,C1,C1,C1,C1,C1,C1,C9,C_,C_ },
    { C_,C_,C9,C1,C6,C6,C1,C1,C1,C6,C6,C1,C1,C9,C_,C_ },
    { C_,C_,C9,C7,C1,C1,C1,C1,C1,C1,C1,C7,C1,C9,C_,C_ },
    { C_,C_,C9,C1,C1,C1,CB,C_,CB,C1,C1,C1,C1,C9,C_,C_ },
    { C_,C_,C_,C9,C1,C4,C4,C4,C4,C4,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C4,C4,C4,C4,C4,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C4,C4,C4,C1,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C1,C1,C1,C1,C1,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C2,C9,C_,C9,C2,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C8,C8,C_,C8,C8,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C8,C8,C_,C8,C8,C_,C_,C_,C_,C_,C_ },
};

/* Jump frame — arms up, feet tucked */
static const unsigned char spr_jump[SPR_H][SPR_W] = {
    { C_,C_,C_,C9,C9,C_,C_,C_,C_,C_,C_,C9,C9,C_,C_,C_ },
    { C_,C_,C_,C9,CA,C9,C9,C_,C_,C9,C9,CA,C9,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C9,C_,C_,C_,C_,C9,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_ },
    { C_,C_,C9,C1,C5,C5,C1,C1,C1,C5,C5,C1,C1,C9,C_,C_ },
    { C_,C_,C9,C1,C5,C6,C1,C1,C1,C5,C6,C1,C1,C9,C_,C_ },
    { C_,C_,C9,C7,C1,C1,C1,C1,C1,C1,C1,C7,C1,C9,C_,C_ },
    { C_,C_,C9,C1,C1,CB,C_,C_,C_,CB,C1,C1,C1,C9,C_,C_ },
    { C_,C_,C_,C9,C1,C4,C4,C4,C4,C4,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C4,C4,C4,C4,C4,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C4,C4,C4,C1,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C1,C1,C1,C1,C1,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C9,C8,C8,C8,C9,C_,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C_,C8,C_,C8,C_,C_,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_ },
};

/* Sleeping frame — curled up */
static const unsigned char spr_sleep[SPR_H][SPR_W] = {
    { C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C9,C_,C_,C_,C_,C9,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,CA,CA,C9,C_,C_,C9,CA,CA,C9,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C9,C_,C_,C_,C_,C9,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_ },
    { C_,C_,C9,C1,C1,C1,C1,C1,C1,C1,C1,C1,C1,C9,C_,C_ },
    { C_,C9,C1,C1,C6,C6,C1,C1,C1,C6,C6,C1,C1,C1,C9,C_ },
    { C_,C9,C7,C1,C1,C1,C1,C1,C1,C1,C1,C1,C7,C1,C9,C_ },
    { C_,C9,C1,C1,C1,C4,C4,CB,C4,C4,C1,C1,C1,C1,C9,C_ },
    { C_,C_,C9,C1,C1,C4,C4,C4,C4,C4,C1,C1,C9,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C9,C8,C8,C8,C9,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C_,C8,C_,C8,C_,C_,C_,C_,C_,C_,C_ },
};

/* Sitting frame */
static const unsigned char spr_sit[SPR_H][SPR_W] = {
    { C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C9,C9,C_,C_,C9,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,CA,CA,C9,C9,CA,CA,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C9,C9,C_,C_,C9,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_ },
    { C_,C_,C9,C1,C5,C5,C1,C1,C1,C5,C5,C1,C1,C9,C_,C_ },
    { C_,C_,C9,C1,C5,C6,C1,C1,C1,C5,C6,C1,C1,C9,C_,C_ },
    { C_,C_,C9,C7,C1,C1,C1,C1,C1,C1,C1,C7,C1,C9,C_,C_ },
    { C_,C_,C9,C1,C1,C1,CB,C_,CB,C1,C1,C1,C1,C9,C_,C_ },
    { C_,C_,C_,C9,C1,C4,C4,C4,C4,C4,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C4,C4,C4,C1,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C9,C1,C1,C1,C1,C1,C9,C9,C_,C_,C_,C_ },
    { C_,C_,C8,C8,C_,C9,C9,C9,C9,C9,C_,C8,C8,C_,C_,C_ },
    { C_,C_,C8,C8,C_,C_,C_,C_,C_,C_,C_,C8,C8,C_,C_,C_ },
};

/* Thinking frame — eyes looking up */
static const unsigned char spr_thinking[SPR_H][SPR_W] = {
    { C_,C_,C_,C_,C_,C9,C9,C_,C_,C9,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,CA,CA,C9,C9,CA,CA,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C9,C9,C_,C_,C9,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_ },
    { C_,C_,C9,C1,C6,C5,C1,C1,C1,C6,C5,C1,C1,C9,C_,C_ },
    { C_,C_,C9,C1,C5,C5,C1,C1,C1,C5,C5,C1,C1,C9,C_,C_ },
    { C_,C_,C9,C7,C1,C1,C1,C1,C1,C1,C1,C7,C1,C9,C_,C_ },
    { C_,C_,C9,C1,C1,C1,CB,C_,CB,C1,C1,C1,C1,C9,C_,C_ },
    { C_,C_,C_,C9,C1,C4,C4,C4,C4,C4,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C4,C4,C4,C4,C4,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C4,C4,C4,C1,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C1,C1,C1,C1,C1,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C2,C9,C_,C9,C2,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C8,C8,C_,C8,C8,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C8,C8,C_,C8,C8,C_,C_,C_,C_,C_,C_ },
};

/* Done frame — happy expressions ^_^ */
static const unsigned char spr_done[SPR_H][SPR_W] = {
    { C_,C_,C_,C_,C_,C9,C9,C_,C_,C9,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,CA,CA,C9,C9,CA,CA,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C9,C9,C_,C_,C9,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C1,C1,C1,C1,C1,C1,C9,C_,C_,C_ },
    { C_,C_,C9,C1,C1,C6,C1,C1,C1,C1,C6,C1,C1,C9,C_,C_ },
    { C_,C_,C9,C1,C6,C1,C6,C1,C1,C6,C1,C6,C1,C9,C_,C_ },
    { C_,C_,C9,C7,C1,C1,C1,C1,C1,C1,C1,C7,C1,C9,C_,C_ },
    { C_,C_,C9,C1,C1,C1,CB,CB,CB,C1,C1,C1,C1,C9,C_,C_ },
    { C_,C_,C_,C9,C1,C4,C4,C4,C4,C4,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C4,C4,C4,C4,C4,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C9,C1,C1,C4,C4,C4,C1,C1,C9,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C1,C1,C1,C1,C1,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C2,C9,C_,C9,C2,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C9,C8,C8,C_,C8,C8,C9,C_,C_,C_,C_,C_ },
    { C_,C_,C_,C_,C_,C8,C8,C_,C8,C8,C_,C_,C_,C_,C_,C_ },
};

/* ── sprite renderer ───────────────────────────────────────────────── */

static void draw_sprite(cairo_t *cr, const unsigned char sprite[SPR_H][SPR_W],
                        double x, double y, int flip) {
    for (int row = 0; row < SPR_H; row++) {
        for (int col = 0; col < SPR_W; col++) {
            unsigned char ci = sprite[row][col];
            if (ci == C_) continue;  /* transparent */

            const RGBA *c = &palette[ci];
            cairo_set_source_rgba(cr, c->r, c->g, c->b, c->a);

            double px = flip ? x + (SPR_W - 1 - col) * PX : x + col * PX;
            double py = y + row * PX;
            cairo_rectangle(cr, px, py, PX, PX);
            cairo_fill(cr);
        }
    }
}

/* ── sleep Z overlay ───────────────────────────────────────────────── */

/* Tiny 5×5 "Z" glyph as pixel art */
static const unsigned char glyph_z[5][5] = {
    { 1,1,1,1,1 },
    { 0,0,0,1,0 },
    { 0,0,1,0,0 },
    { 0,1,0,0,0 },
    { 1,1,1,1,1 },
};

static void draw_z(cairo_t *cr, double x, double y, int size) {
    const RGBA *c = &palette[CC];
    cairo_set_source_rgba(cr, c->r, c->g, c->b, c->a);
    for (int row = 0; row < 5; row++) {
        for (int col = 0; col < 5; col++) {
            if (!glyph_z[row][col]) continue;
            cairo_rectangle(cr, x + col * size, y + row * size, size, size);
            cairo_fill(cr);
        }
    }
}

static void draw_sleep_zs(cairo_t *cr, const Roamer *r, double base_x, double base_y) {
    int count = r->sleep_z_frame + 1;
    if (count > 3) count = 3;

    /* z positions relative to head, floating upward */
    double offsets[][2] = { {38, -6}, {48, -18}, {56, -30} };
    int sizes[] = { 1, 2, 2 };
    double float_y = sin(r->tick * 0.08) * 2;

    for (int i = 0; i < count; i++) {
        draw_z(cr, base_x + offsets[i][0],
               base_y + offsets[i][1] + float_y * (i + 1) * 0.5,
               sizes[i]);
    }
}

/* ── agent animation helpers ────────────────────────────────────────── */

static void draw_thought_dots(cairo_t *cr, const Roamer *r, double base_x, double base_y) {
    double float_y = sin(r->tick * 0.1) * 2;
    const RGBA *c = &palette[CC];
    cairo_set_source_rgba(cr, c->r, c->g, c->b, c->a);

    /* Dot 1 (small) */
    cairo_rectangle(cr, base_x + 20, base_y - 2 + float_y * 0.5, 2, 2);
    cairo_fill(cr);

    /* Dot 2 (medium) */
    cairo_rectangle(cr, base_x + 24, base_y - 8 + float_y, 3, 3);
    cairo_fill(cr);

    /* Dot 3 (big thought cloud) */
    cairo_rectangle(cr, base_x + 30, base_y - 16 + float_y * 1.5, 5, 4);
    cairo_fill(cr);
}

static void draw_loading_loop(cairo_t *cr, double cx, double cy, int tick) {
    int step = (tick / 2) % 8;
    double offsets[8][2] = {
        {0, -8}, {6, -6}, {8, 0}, {6, 6},
        {0, 8}, {-6, 6}, {-8, 0}, {-6, -6}
    };
    for (int i = 0; i < 8; i++) {
        double px = cx + offsets[i][0] * PX / 3.0;
        double py = cy + offsets[i][1] * PX / 3.0;
        if (i == step) {
            const RGBA *c = &palette[C3];
            cairo_set_source_rgba(cr, c->r, c->g, c->b, c->a);
            cairo_rectangle(cr, px - 1.5, py - 1.5, 3, 3);
        } else if ((i + 1) % 8 == step || (i + 7) % 8 == step) {
            const RGBA *c = &palette[C1];
            cairo_set_source_rgba(cr, c->r, c->g, c->b, c->a);
            cairo_rectangle(cr, px - 1, py - 1, 2, 2);
        } else {
            const RGBA *c = &palette[C2];
            cairo_set_source_rgba(cr, c->r, c->g, c->b, c->a);
            cairo_rectangle(cr, px - 0.5, py - 0.5, 1, 1);
        }
        cairo_fill(cr);
    }
}

static void draw_sparkles(cairo_t *cr, const Roamer *r, double base_x, double base_y) {
    int t = r->tick;
    cairo_set_source_rgba(cr, 1.0, 0.9, 0.5, 0.8);

    /* Sparkle 1 */
    double x1 = base_x + 8 + sin(t * 0.15) * 3;
    double y1 = base_y - 4 - (t % 20) * 0.8;
    cairo_rectangle(cr, x1, y1, 2, 2);
    cairo_fill(cr);

    /* Sparkle 2 */
    double x2 = base_x + 36 + cos(t * 0.1) * 3;
    double y2 = base_y - 12 - ((t + 10) % 20) * 0.8;
    cairo_rectangle(cr, x2, y2, 2, 2);
    cairo_fill(cr);
}

/* ── shadow ────────────────────────────────────────────────────────── */

static void draw_shadow(cairo_t *cr, double x, double y, double jump_y) {
    /* Simple pixel shadow — a flat oval of dark pixels under the character */
    double alpha = 0.12 - fabs(jump_y) * 0.001;
    if (alpha < 0.03) alpha = 0.03;
    cairo_set_source_rgba(cr, 0, 0, 0, alpha);

    double shadow_y = y + SPR_H * PX + 1;
    double cx = x + (SPR_W * PX) / 2.0;

    /* 3-row pixel shadow */
    cairo_rectangle(cr, cx - 6 * PX, shadow_y,       12 * PX, PX);
    cairo_fill(cr);
    cairo_set_source_rgba(cr, 0, 0, 0, alpha * 0.5);
    cairo_rectangle(cr, cx - 5 * PX, shadow_y + PX,  10 * PX, PX);
    cairo_fill(cr);
}

static void rounded_rect(cairo_t *cr, double x, double y, double w, double h, double r) {
    cairo_new_sub_path(cr);
    cairo_arc(cr, x + w - r, y + r, r, -M_PI/2.0, 0);
    cairo_arc(cr, x + w - r, y + h - r, r, 0, M_PI/2.0);
    cairo_arc(cr, x + r, y + h - r, r, M_PI/2.0, M_PI);
    cairo_arc(cr, x + r, y + r, r, M_PI, 3.0*M_PI/2.0);
    cairo_close_path(cr);
}

static PangoLayout *create_text_layout(cairo_t *cr, const char *text,
                                       double max_width, int font_size) {
    PangoLayout *layout = pango_cairo_create_layout(cr);
    PangoFontDescription *font = pango_font_description_new();
    pango_font_description_set_family(font, "DejaVu Sans Mono, monospace");
    pango_font_description_set_size(font, font_size * PANGO_SCALE);
    pango_font_description_set_weight(font, PANGO_WEIGHT_NORMAL);
    pango_layout_set_font_description(layout, font);
    pango_font_description_free(font);

    pango_layout_set_text(layout, text, -1);
    pango_layout_set_width(layout, (int)(max_width * PANGO_SCALE));
    pango_layout_set_wrap(layout, PANGO_WRAP_CHAR);
    pango_layout_set_auto_dir(layout, TRUE);
    return layout;
}

static void get_wrapped_text_dimensions(cairo_t *cr, const char *text,
                                        double max_text_width,
                                        double *out_w, double *out_h) {
    PangoLayout *layout = create_text_layout(cr, text, max_text_width, 12);
    int w = 0, h = 0;
    pango_layout_get_pixel_size(layout, &w, &h);
    g_object_unref(layout);
    *out_w = (double)w;
    *out_h = (double)h;
}

static void draw_wrapped_text(cairo_t *cr, const char *text,
                              double x, double y, double max_width) {
    cairo_save(cr);
    PangoLayout *layout = create_text_layout(cr, text, max_width, 12);
    cairo_set_source_rgb(cr, 1.0, 1.0, 1.0);
    cairo_move_to(cr, x, y);
    pango_cairo_show_layout(cr, layout);
    g_object_unref(layout);
    cairo_restore(cr);
}

void roamer_get_speech_layout(cairo_t *cr, const Roamer *r, int screen_width,
                              SpeechLayout *layout) {
    memset(layout, 0, sizeof(*layout));
    if (!r->speech_active || r->speech_text[0] == '\0') {
        return;
    }

    double text_w = 0, text_h = 0;
    double max_text_w = 350.0;
    if (screen_width > 0) {
        max_text_w = screen_width - 60.0;
        if (max_text_w < 350.0) max_text_w = 350.0;
        if (max_text_w > 760.0) max_text_w = 760.0;
    }
    get_wrapped_text_dimensions(cr, r->speech_text, max_text_w, &text_w, &text_h);

    double bubble_w = text_w + 28.0;
    if (bubble_w < 178.0) bubble_w = 178.0;
    if (bubble_w > max_text_w + 28.0) bubble_w = max_text_w + 28.0;

    double button_h = 20.0;
    double controls_h = button_h + 10.0;
    double bubble_h = text_h + 24.0 + controls_h;
    if (bubble_h < 66.0) bubble_h = 66.0;

    double base_x = r->x;
    double base_y = r->y + r->jump_y;
    double pet_center_x = base_x + (SPR_W * PX) / 2.0;
    double bx = pet_center_x - bubble_w / 2.0;
    if (bx < 10.0) bx = 10.0;
    if (screen_width > 0 && bx + bubble_w > screen_width - 10.0) {
        bx = screen_width - bubble_w - 10.0;
        if (bx < 10.0) bx = 10.0;
    }

    double by = base_y - bubble_h - 10.0;
    if (by < 10.0) by = 10.0;

    layout->active = 1;
    layout->bubble_x = bx;
    layout->bubble_y = by;
    layout->bubble_w = bubble_w;
    layout->bubble_h = bubble_h;
    layout->text_x = bx + 14.0;
    layout->text_y = by + 18.0;
    layout->text_w = bubble_w - 28.0;
    layout->line_h = 0.0;
    layout->close_w = 16.0;
    layout->close_h = 16.0;
    layout->close_x = bx + bubble_w - layout->close_w - 6.0;
    layout->close_y = by + 6.0;
    layout->continue_w = 88.0;
    layout->continue_h = button_h;
    layout->continue_x = bx + bubble_w - layout->continue_w - 10.0;
    layout->continue_y = by + bubble_h - layout->continue_h - 8.0;
}

static void draw_button_label(cairo_t *cr, const char *label, double x, double y) {
    PangoLayout *layout = create_text_layout(cr, label, 90.0, 10);
    cairo_set_source_rgb(cr, 0.08, 0.12, 0.20);
    cairo_move_to(cr, x, y);
    pango_cairo_show_layout(cr, layout);
    g_object_unref(layout);
}

/* ── public draw function ──────────────────────────────────────────── */

void roamer_draw(cairo_t *cr, const Roamer *r, int screen_width) {
    double base_x = r->x;
    double base_y = r->y + r->jump_y;
    int flip = (r->direction == -1);

    /* shadow always at ground level */
    draw_shadow(cr, r->x, r->y, r->jump_y);

    /* pick sprite frame */
    const unsigned char (*sprite)[SPR_W] = NULL;

    switch (r->state) {
    case ST_WALKING:
    case ST_LOOPING:
        /* alternate walk frames every 8 ticks */
        sprite = (r->tick / 8) % 2 == 0 ? spr_walk1 : spr_walk2;
        if (r->state == ST_LOOPING) {
            draw_loading_loop(cr, base_x + (SPR_W * PX) / 2.0, base_y - 6, r->tick);
        }
        break;

    case ST_IDLE:
    case ST_LOOKING:
        sprite = r->is_blinking ? spr_blink : spr_idle;
        break;

    case ST_JUMPING:
        sprite = spr_jump;
        break;

    case ST_SLEEPING:
        sprite = spr_sleep;
        draw_sleep_zs(cr, r, base_x, base_y);
        break;

    case ST_SITTING:
        sprite = r->is_blinking ? spr_blink : spr_sit;
        break;

    case ST_THINKING:
        sprite = spr_thinking;
        draw_thought_dots(cr, r, base_x, base_y);
        break;

    case ST_DONE:
        sprite = spr_done;
        draw_sparkles(cr, r, base_x, base_y);
        break;

    case ST_HOVER:
    case ST_SPEAKING:
        sprite = r->is_blinking ? spr_blink : spr_idle;
        break;

    default:
        sprite = spr_idle;
        break;
    }

    draw_sprite(cr, sprite, base_x, base_y, flip);

    SpeechLayout speech;
    roamer_get_speech_layout(cr, r, screen_width, &speech);
    if (speech.active) {
        double bx = speech.bubble_x;
        double by = speech.bubble_y;
        double bubble_w = speech.bubble_w;
        double bubble_h = speech.bubble_h;
        
        /* Background bubble (translucent dark blue/grey) */
        cairo_set_source_rgba(cr, 0.08, 0.12, 0.20, 0.85);
        rounded_rect(cr, bx, by, bubble_w, bubble_h, 6);
        cairo_fill(cr);
        
        /* White border */
        cairo_set_source_rgba(cr, 0.82, 0.94, 0.90, 0.9);
        cairo_set_line_width(cr, 1.5);
        rounded_rect(cr, bx, by, bubble_w, bubble_h, 6);
        cairo_stroke(cr);
        
        /* Triangle tail pointing to pet's head */
        cairo_set_source_rgba(cr, 0.08, 0.12, 0.20, 0.85);
        cairo_move_to(cr, base_x + (SPR_W * PX) / 2.0 - 4, by + bubble_h);
        cairo_line_to(cr, base_x + (SPR_W * PX) / 2.0, by + bubble_h + 6);
        cairo_line_to(cr, base_x + (SPR_W * PX) / 2.0 + 4, by + bubble_h);
        cairo_close_path(cr);
        cairo_fill(cr);
        
        /* Draw the tail border lines */
        cairo_set_source_rgba(cr, 0.82, 0.94, 0.90, 0.9);
        cairo_move_to(cr, base_x + (SPR_W * PX) / 2.0 - 4, by + bubble_h);
        cairo_line_to(cr, base_x + (SPR_W * PX) / 2.0, by + bubble_h + 6);
        cairo_line_to(cr, base_x + (SPR_W * PX) / 2.0 + 4, by + bubble_h);
        cairo_stroke(cr);
        
        /* Wrapped text inside */
        draw_wrapped_text(cr, r->speech_text, speech.text_x, speech.text_y,
                          speech.text_w);

        /* Continue conversation button */
        cairo_set_source_rgba(cr, 0.82, 0.94, 0.90, 0.95);
        rounded_rect(cr, speech.continue_x, speech.continue_y,
                     speech.continue_w, speech.continue_h, 5);
        cairo_fill(cr);
        draw_button_label(cr, "Continue", speech.continue_x + 11.0,
                          speech.continue_y + 4.0);

        /* Close button */
        cairo_set_source_rgba(cr, 0.08, 0.12, 0.20, 0.95);
        rounded_rect(cr, speech.close_x, speech.close_y,
                     speech.close_w, speech.close_h, 4);
        cairo_fill(cr);
        cairo_set_source_rgba(cr, 0.82, 0.94, 0.90, 0.95);
        cairo_set_line_width(cr, 1.5);
        cairo_move_to(cr, speech.close_x + 4.0, speech.close_y + 4.0);
        cairo_line_to(cr, speech.close_x + speech.close_w - 4.0,
                      speech.close_y + speech.close_h - 4.0);
        cairo_move_to(cr, speech.close_x + speech.close_w - 4.0,
                      speech.close_y + 4.0);
        cairo_line_to(cr, speech.close_x + 4.0,
                      speech.close_y + speech.close_h - 4.0);
        cairo_stroke(cr);
    }
}
