/*
 * roamer.h — Central header: shared types, constants, and includes.
 */
#pragma once

/* ── X11 ──────────────────────────────────────────────────────────── */
#include <X11/Xlib.h>
#include <X11/Xatom.h>
#include <X11/Xutil.h>
#include <X11/extensions/shape.h>
#include <X11/extensions/Xfixes.h>
#include <X11/extensions/Xrender.h>

/* ── Cairo ────────────────────────────────────────────────────────── */
#include <cairo/cairo.h>
#include <cairo/cairo-xlib.h>
#include <cairo/cairo-xlib-xrender.h>

/* ── C standard ───────────────────────────────────────────────────── */
#include <math.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/select.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>
#include <errno.h>

/* ── constants ────────────────────────────────────────────────────── */

#define TARGET_FPS      20
#define FRAME_US        (1000000 / TARGET_FPS)
#define WIN_HEIGHT      240
#define CHAR_W          72  /* 24 sprite px × 3 scale */
#define CHAR_H          60  /* 20 sprite px × 3 scale */
#define SPEECH_SECONDS  30
#define SPEECH_TIMER    (TARGET_FPS * SPEECH_SECONDS)

#ifndef M_PI
#define M_PI 3.14159265358979323846
#endif

/* ── roamer state ─────────────────────────────────────────────────── */

enum RoamerState {
    ST_WALKING,
    ST_IDLE,
    ST_LOOKING,
    ST_JUMPING,
    ST_SLEEPING,
    ST_SITTING,
    ST_THINKING,
    ST_DONE,
    ST_LOOPING,
    ST_HOVER,
    ST_SPEAKING,
    ST_STREAMING,
    ST_COUNT
};

typedef struct {
    /* position & motion */
    double x, y;
    double vx;
    int    direction; /* +1 right, -1 left */

    /* animation */
    double walk_cycle;
    int    tick;

    /* state machine */
    enum RoamerState state;
    int  state_timer;
    int  state_duration;

    /* jump */
    double jump_vy;
    double jump_y;

    /* blink */
    int  blink_timer;
    int  is_blinking;

    /* sleep z animation */
    int  sleep_z_frame;

    /* music notes animation */
    int  music_playing;

    /* speech bubble */
    char speech_text[4096];
    int  speech_active;
    int  speech_timer;
} Roamer;

/* ── roamer API ───────────────────────────────────────────────────── */

void roamer_init(Roamer *r, double ground_y);
void roamer_update(Roamer *r, int screen_width);
void roamer_set_agent_state(Roamer *r, enum RoamerState state);
void roamer_clear_speech(Roamer *r);
