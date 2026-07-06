/*
 * roamer.c — State machine and behavior logic.
 */
#include "roamer.h"

/* ── helpers ───────────────────────────────────────────────────────── */

static int rand_range(int lo, int hi) {
    return lo + rand() % (hi - lo + 1);
}

static double rand_double(void) {
    return (double)rand() / (double)RAND_MAX;
}

/* ── init ──────────────────────────────────────────────────────────── */

void roamer_init(Roamer *r, double ground_y) {
    memset(r, 0, sizeof(*r));
    r->x         = 200.0;
    r->y         = ground_y;
    r->vx        = 1.5;
    r->direction  = 1;
    r->state     = ST_WALKING;
    r->blink_timer = rand_range(80, 200);
}

/* ── state transitions ────────────────────────────────────────────── */

static void enter_random_state(Roamer *r) {
    /* weighted random pick */
    int weights[] = { 30, 25, 20, 10, 15 }; /* idle, look, jump, sleep, sit */
    int total = 0;
    for (int i = 0; i < 5; i++) total += weights[i];
    int roll = rand() % total, acc = 0;
    enum RoamerState choices[] = { ST_IDLE, ST_LOOKING, ST_JUMPING, ST_SLEEPING, ST_SITTING };
    enum RoamerState pick = ST_IDLE;
    for (int i = 0; i < 5; i++) {
        acc += weights[i];
        if (roll < acc) { pick = choices[i]; break; }
    }

    r->state = pick;
    r->state_timer = 0;

    switch (pick) {
        case ST_IDLE:     r->state_duration = rand_range(60, 150); break;
        case ST_LOOKING:  r->state_duration = rand_range(80, 160); break;
        case ST_JUMPING:  r->jump_vy = -7.0; r->jump_y = 0; break;
        case ST_SLEEPING: r->state_duration = rand_range(200, 400); r->sleep_z_frame = 0; break;
        case ST_SITTING:  r->state_duration = rand_range(100, 250); break;
        default: break;
    }
}

/* ── per-state update helpers ─────────────────────────────────────── */

static void update_walking(Roamer *r, int screen_width) {
    r->walk_cycle += 0.15;
    r->x += r->vx * r->direction;
    if (r->x > screen_width - CHAR_W - 20) {
        r->x = screen_width - CHAR_W - 20;
        r->direction = -1;
    } else if (r->x < 20) {
        r->x = 20;
        r->direction = 1;
    }
    r->state_timer++;
    if (r->state_timer > 120 && rand_double() < 0.008)
        enter_random_state(r);
}

static void update_idle(Roamer *r) {
    r->state_timer++;
    if (r->state_timer > r->state_duration) {
        r->state = ST_WALKING; r->state_timer = 0;
    }
}

static void update_looking(Roamer *r) {
    r->state_timer++;
    if (r->state_timer == r->state_duration / 3)
        r->direction *= -1;
    else if (r->state_timer == (r->state_duration * 2) / 3)
        r->direction *= -1;
    if (r->state_timer > r->state_duration) {
        r->state = ST_WALKING; r->state_timer = 0;
    }
}

static void update_jumping(Roamer *r) {
    r->jump_vy += 0.5;
    r->jump_y += r->jump_vy;
    if (r->jump_y >= 0) {
        r->jump_y = 0; r->jump_vy = 0;
        r->state = ST_WALKING; r->state_timer = 0;
    }
}

static void update_sleeping(Roamer *r) {
    r->state_timer++;
    if (r->tick % 30 == 0)
        r->sleep_z_frame = (r->sleep_z_frame + 1) % 3;
    if (r->state_timer > r->state_duration) {
        r->state = ST_WALKING; r->state_timer = 0;
    }
}

static void update_sitting(Roamer *r) {
    r->state_timer++;
    if (r->state_timer > r->state_duration) {
        r->state = ST_WALKING; r->state_timer = 0;
    }
}

static void update_thinking(Roamer *r) {
    r->state_timer++;
    /* Stay in place, can bob gently */
    r->walk_cycle += 0.05;
}

static void update_looping(Roamer *r) {
    r->state_timer++;
    /* Animate loop/loading wheel */
    r->walk_cycle += 0.15;
}

static void update_streaming(Roamer *r) {
    r->state_timer++;
    /* Stay planted while drawing typing frames. */
    r->walk_cycle += 0.05;
}

static void update_done(Roamer *r) {
    r->state_timer++;
    if (r->jump_y < 0 || r->jump_vy != 0) {
        r->jump_vy += 0.5;
        r->jump_y += r->jump_vy;
        if (r->jump_y >= 0) {
            r->jump_y = 0; r->jump_vy = 0;
        }
    }
    if (r->state_timer > r->state_duration) {
        r->state = ST_WALKING; r->state_timer = 0;
    }
}

static void update_hover(Roamer *r) {
    r->state_timer++;
    /* Stay in place, look curious */
    r->walk_cycle += 0.05;
    if (r->state_timer == 20) { /* 1 second at 20 fps */
        char cmd[512];
        const char *home = getenv("HOME");
        snprintf(cmd, sizeof(cmd), "%s/.roamer/bin/roamer-ask &", home ? home : "/usr/local/bin");
        if (system(cmd) == -1) {
            perror("system");
        }
        r->state = ST_WALKING; r->state_timer = 0;
    }
}

static void update_speaking(Roamer *r) {
    r->state_timer++;
    /* Stay in place, breathe */
    r->walk_cycle += 0.05;
}

/* ── main update ──────────────────────────────────────────────────── */

void roamer_update(Roamer *r, int screen_width) {
    r->tick++;

    /* speech countdown */
    if (r->speech_active && r->speech_timer > 0) {
        r->speech_timer--;
        if (r->speech_timer == 0) {
            r->speech_active = 0;
            r->speech_text[0] = '\0';
            if (r->state == ST_SPEAKING) {
                r->state = ST_WALKING;
                r->state_timer = 0;
            }
        }
    }

    /* blink */
    r->blink_timer--;
    if (r->blink_timer <= 0) {
        if (r->is_blinking) {
            r->is_blinking = 0;
            r->blink_timer = rand_range(80, 200);
        } else {
            r->is_blinking = 1;
            r->blink_timer = 6;
        }
    }

    switch (r->state) {
    case ST_WALKING:  update_walking(r, screen_width); break;
    case ST_IDLE:     update_idle(r);                  break;
    case ST_LOOKING:  update_looking(r);               break;
    case ST_JUMPING:  update_jumping(r);               break;
    case ST_SLEEPING: update_sleeping(r);              break;
    case ST_SITTING:  update_sitting(r);               break;
    case ST_THINKING: update_thinking(r);              break;
    case ST_LOOPING:  update_looping(r);               break;
    case ST_STREAMING:update_streaming(r);             break;
    case ST_DONE:     update_done(r);                  break;
    case ST_HOVER:    update_hover(r);                 break;
    case ST_SPEAKING: update_speaking(r);              break;
    default: break;
    }
}

void roamer_set_agent_state(Roamer *r, enum RoamerState state) {
    r->state = state;
    r->state_timer = 0;
    if (state == ST_DONE) {
        r->state_duration = 60; /* 3 seconds at 20 fps */
        r->jump_vy = -4.0;      /* small happy hop */
        r->jump_y = 0;
    }
}

void roamer_clear_speech(Roamer *r) {
    r->speech_active = 0;
    r->speech_timer = 0;
    r->speech_text[0] = '\0';
    if (r->state == ST_SPEAKING) {
        r->state = ST_WALKING;
        r->state_timer = 0;
    }
}
