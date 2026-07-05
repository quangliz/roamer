/*
 * roamer.c — A lightweight desktop pet that roams the bottom edge of your screen.
 *
 * Stack: raw X11 + Cairo + XShape/XFixes (input passthrough)
 * Memory: ~2-3 MB RSS
 * CPU: <0.5% at 20 fps
 *
 * Build:
 *   make
 *
 * Usage:
 *   ./roamer              # run in foreground
 *   ./roamer --daemon      # fork to background, write PID to ~/.cache/roamer.pid
 *   ./roamer --stop        # kill a running daemon
 *
 * Dependencies (dev packages):
 *   libx11-dev libxext-dev libxfixes-dev libxrender-dev libcairo2-dev
 */

#include <X11/Xlib.h>
#include <X11/Xatom.h>
#include <X11/Xutil.h>
#include <X11/extensions/shape.h>
#include <X11/extensions/Xfixes.h>
#include <X11/extensions/Xrender.h>
#include <cairo/cairo.h>
#include <cairo/cairo-xlib.h>
#include <cairo/cairo-xlib-xrender.h>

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

/* ── constants ─────────────────────────────────────────────────────── */

#define TARGET_FPS      20
#define FRAME_US        (1000000 / TARGET_FPS)
#define WIN_HEIGHT      80
#define CHAR_W          40
#define CHAR_H          50
#define PID_FILE_FMT    "%s/.cache/roamer.pid"

#ifndef M_PI
#define M_PI 3.14159265358979323846
#endif

/* ── roamer state ──────────────────────────────────────────────────── */

enum RoamerState {
    ST_WALKING,
    ST_IDLE,
    ST_LOOKING,
    ST_JUMPING,
    ST_SLEEPING,
    ST_SITTING,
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
} Roamer;

/* ── globals ───────────────────────────────────────────────────────── */

static volatile sig_atomic_t g_quit = 0;
static int g_screen_w = 0;

/* ── helpers ───────────────────────────────────────────────────────── */

static int rand_range(int lo, int hi) {
    return lo + rand() % (hi - lo + 1);
}

static double rand_double(void) {
    return (double)rand() / (double)RAND_MAX;
}

/* ── PID file ──────────────────────────────────────────────────────── */

static void pid_path(char *buf, size_t len) {
    const char *home = getenv("HOME");
    snprintf(buf, len, PID_FILE_FMT, home ? home : "/tmp");
}

static void write_pid_file(void) {
    char path[512];
    pid_path(path, sizeof(path));
    FILE *f = fopen(path, "w");
    if (f) { fprintf(f, "%d\n", getpid()); fclose(f); }
}

static void remove_pid_file(void) {
    char path[512];
    pid_path(path, sizeof(path));
    unlink(path);
}

static pid_t read_pid_file(void) {
    char path[512];
    pid_path(path, sizeof(path));
    FILE *f = fopen(path, "r");
    if (!f) return 0;
    pid_t pid = 0;
    if (fscanf(f, "%d", &pid) != 1) pid = 0;
    fclose(f);
    return pid;
}

/* ── signal handler ────────────────────────────────────────────────── */

static void on_signal(int sig) {
    (void)sig;
    g_quit = 1;
}

/* ── roamer logic ──────────────────────────────────────────────────── */

static void roamer_init(Roamer *r, double ground_y) {
    memset(r, 0, sizeof(*r));
    r->x         = 200.0;
    r->y         = ground_y;
    r->vx        = 1.5;
    r->direction  = 1;
    r->state     = ST_WALKING;
    r->blink_timer = rand_range(80, 200);
}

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

static void roamer_update(Roamer *r) {
    r->tick++;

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
    case ST_WALKING:
        r->walk_cycle += 0.15;
        r->x += r->vx * r->direction;
        if (r->x > g_screen_w - CHAR_W - 20) {
            r->x = g_screen_w - CHAR_W - 20;
            r->direction = -1;
        } else if (r->x < 20) {
            r->x = 20;
            r->direction = 1;
        }
        r->state_timer++;
        if (r->state_timer > 120 && rand_double() < 0.008)
            enter_random_state(r);
        break;

    case ST_IDLE:
        r->state_timer++;
        if (r->state_timer > r->state_duration) {
            r->state = ST_WALKING; r->state_timer = 0;
        }
        break;

    case ST_LOOKING:
        r->state_timer++;
        if (r->state_timer == r->state_duration / 3)
            r->direction *= -1;
        else if (r->state_timer == (r->state_duration * 2) / 3)
            r->direction *= -1;
        if (r->state_timer > r->state_duration) {
            r->state = ST_WALKING; r->state_timer = 0;
        }
        break;

    case ST_JUMPING:
        r->jump_vy += 0.5;
        r->jump_y += r->jump_vy;
        if (r->jump_y >= 0) {
            r->jump_y = 0; r->jump_vy = 0;
            r->state = ST_WALKING; r->state_timer = 0;
        }
        break;

    case ST_SLEEPING:
        r->state_timer++;
        if (r->tick % 30 == 0)
            r->sleep_z_frame = (r->sleep_z_frame + 1) % 3;
        if (r->state_timer > r->state_duration) {
            r->state = ST_WALKING; r->state_timer = 0;
        }
        break;

    case ST_SITTING:
        r->state_timer++;
        if (r->state_timer > r->state_duration) {
            r->state = ST_WALKING; r->state_timer = 0;
        }
        break;

    default: break;
    }
}

/* ── drawing (Cairo) ───────────────────────────────────────────────── */

static void rounded_rect(cairo_t *cr, double x, double y, double w, double h, double rad) {
    cairo_move_to(cr, x + rad, y);
    cairo_line_to(cr, x + w - rad, y);
    cairo_arc(cr, x + w - rad, y + rad, rad, -M_PI / 2, 0);
    cairo_line_to(cr, x + w, y + h - rad);
    cairo_arc(cr, x + w - rad, y + h - rad, rad, 0, M_PI / 2);
    cairo_line_to(cr, x + rad, y + h);
    cairo_arc(cr, x + rad, y + h - rad, rad, M_PI / 2, M_PI);
    cairo_line_to(cr, x, y + rad);
    cairo_arc(cr, x + rad, y + rad, rad, M_PI, 3 * M_PI / 2);
    cairo_close_path(cr);
}

static void draw_feet(cairo_t *cr, const Roamer *r, double bounce) {
    cairo_set_source_rgb(cr, 0.25, 0.65, 0.55);

    if (r->state == ST_WALKING) {
        double lo = sin(r->walk_cycle) * 4;
        double ro = sin(r->walk_cycle + M_PI) * 4;
        cairo_save(cr);
        cairo_translate(cr, 10 + lo, CHAR_H - 6 - bounce);
        rounded_rect(cr, 0, 0, 10, 8, 3); cairo_fill(cr);
        cairo_restore(cr);
        cairo_save(cr);
        cairo_translate(cr, 22 + ro, CHAR_H - 6 - bounce);
        rounded_rect(cr, 0, 0, 10, 8, 3); cairo_fill(cr);
        cairo_restore(cr);
    } else if (r->state == ST_SITTING) {
        cairo_save(cr); cairo_translate(cr, 6, CHAR_H - 5);
        rounded_rect(cr, 0, 0, 12, 7, 3); cairo_fill(cr); cairo_restore(cr);
        cairo_save(cr); cairo_translate(cr, 22, CHAR_H - 5);
        rounded_rect(cr, 0, 0, 12, 7, 3); cairo_fill(cr); cairo_restore(cr);
    } else {
        cairo_save(cr); cairo_translate(cr, 10, CHAR_H - 6);
        rounded_rect(cr, 0, 0, 10, 8, 3); cairo_fill(cr); cairo_restore(cr);
        cairo_save(cr); cairo_translate(cr, 22, CHAR_H - 6);
        rounded_rect(cr, 0, 0, 10, 8, 3); cairo_fill(cr); cairo_restore(cr);
    }
}

static void draw_body(cairo_t *cr, const Roamer *r, double bounce) {
    (void)r;
    double cx = CHAR_W / 2.0;
    double body_h = 36, body_w = 36;
    double body_y = CHAR_H - 12 - bounce;

    /* main body ellipse */
    cairo_save(cr);
    cairo_translate(cr, cx, body_y - body_h / 2);
    cairo_scale(cr, body_w / 2, body_h / 2);
    cairo_arc(cr, 0, 0, 1, 0, 2 * M_PI);
    cairo_restore(cr);
    cairo_set_source_rgb(cr, 0.3, 0.8, 0.7);
    cairo_fill(cr);

    /* head bump */
    double head_r = 16;
    double head_y = body_y - body_h / 2 - 4;
    cairo_arc(cr, cx, head_y, head_r, 0, 2 * M_PI);
    cairo_fill(cr);

    /* ears */
    double ear_y = head_y - head_r + 2;
    cairo_arc(cr, cx - 8, ear_y, 5, 0, 2 * M_PI); cairo_fill(cr);
    cairo_arc(cr, cx + 8, ear_y, 5, 0, 2 * M_PI); cairo_fill(cr);
    /* inner ear */
    cairo_set_source_rgb(cr, 0.21, 0.56, 0.49);
    cairo_arc(cr, cx - 8, ear_y, 3, 0, 2 * M_PI); cairo_fill(cr);
    cairo_arc(cr, cx + 8, ear_y, 3, 0, 2 * M_PI); cairo_fill(cr);
}

static void draw_belly(cairo_t *cr, double bounce) {
    double cx = CHAR_W / 2.0;
    double body_y = CHAR_H - 12 - bounce;
    cairo_save(cr);
    cairo_translate(cr, cx, body_y - 2);
    cairo_scale(cr, 12, 14);
    cairo_arc(cr, 0, 0, 1, 0, 2 * M_PI);
    cairo_restore(cr);
    cairo_set_source_rgb(cr, 0.85, 0.95, 0.92);
    cairo_fill(cr);
}

static void draw_face(cairo_t *cr, const Roamer *r, double bounce) {
    double cx = CHAR_W / 2.0;
    double body_y = CHAR_H - 12 - bounce;
    double head_y = body_y - 36.0 / 2 - 4;
    double eye_y  = head_y - 1;
    double lex = cx - 6, rex = cx + 6;

    if (r->state == ST_SLEEPING || r->is_blinking) {
        /* closed eyes */
        cairo_set_source_rgb(cr, 0.15, 0.15, 0.2);
        cairo_set_line_width(cr, 1.5);
        cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);
        cairo_move_to(cr, lex - 3, eye_y);
        cairo_curve_to(cr, lex - 1, eye_y + 3, lex + 1, eye_y + 3, lex + 3, eye_y);
        cairo_stroke(cr);
        cairo_move_to(cr, rex - 3, eye_y);
        cairo_curve_to(cr, rex - 1, eye_y + 3, rex + 1, eye_y + 3, rex + 3, eye_y);
        cairo_stroke(cr);
    } else {
        /* eye whites */
        cairo_set_source_rgb(cr, 1, 1, 1);
        cairo_arc(cr, lex, eye_y, 4, 0, 2 * M_PI); cairo_fill(cr);
        cairo_arc(cr, rex, eye_y, 4, 0, 2 * M_PI); cairo_fill(cr);
        /* pupils */
        double po = 1.2 * r->direction;
        cairo_set_source_rgb(cr, 0.15, 0.15, 0.2);
        cairo_arc(cr, lex + po, eye_y + 0.5, 2.2, 0, 2 * M_PI); cairo_fill(cr);
        cairo_arc(cr, rex + po, eye_y + 0.5, 2.2, 0, 2 * M_PI); cairo_fill(cr);
        /* shine */
        cairo_set_source_rgba(cr, 1, 1, 1, 0.9);
        cairo_arc(cr, lex + po - 0.8, eye_y - 0.8, 0.9, 0, 2 * M_PI); cairo_fill(cr);
        cairo_arc(cr, rex + po - 0.8, eye_y - 0.8, 0.9, 0, 2 * M_PI); cairo_fill(cr);
    }

    /* cheeks */
    cairo_set_source_rgba(cr, 0.95, 0.6, 0.6, 0.5);
    cairo_arc(cr, cx - 11, eye_y + 5, 4, 0, 2 * M_PI); cairo_fill(cr);
    cairo_arc(cr, cx + 11, eye_y + 5, 4, 0, 2 * M_PI); cairo_fill(cr);

    /* mouth */
    double my = eye_y + 7;
    cairo_set_source_rgb(cr, 0.15, 0.15, 0.2);
    cairo_set_line_width(cr, 1.2);
    cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);

    if (r->state == ST_SLEEPING) {
        cairo_arc(cr, cx, my + 1, 2, 0, M_PI); cairo_stroke(cr);
    } else if (r->state == ST_JUMPING && r->jump_vy < 0) {
        cairo_save(cr);
        cairo_translate(cr, cx, my + 1);
        cairo_scale(cr, 3, 2.5);
        cairo_arc(cr, 0, 0, 1, 0, M_PI);
        cairo_restore(cr);
        cairo_fill(cr);
    } else {
        cairo_move_to(cr, cx - 4, my);
        cairo_curve_to(cr, cx - 2, my + 4, cx + 2, my + 4, cx + 4, my);
        cairo_stroke(cr);
    }
}

static void draw_sleep_z(cairo_t *cr, const Roamer *r, double bounce) {
    double cx = CHAR_W / 2.0;
    double body_y = CHAR_H - 12 - bounce;
    double head_y = body_y - 36.0 / 2 - 4;

    cairo_set_source_rgba(cr, 0.3, 0.3, 0.5, 0.7);
    cairo_select_font_face(cr, "Sans", CAIRO_FONT_SLANT_ITALIC, CAIRO_FONT_WEIGHT_BOLD);

    double sizes[]   = { 9, 12, 15 };
    double ox[]      = { 8, 16, 24 };
    double oy[]      = { -22, -34, -48 };
    int count = r->sleep_z_frame + 1;
    if (count > 3) count = 3;

    for (int i = 0; i < count; i++) {
        double fy = sin(r->tick * 0.05 + i) * 3;
        cairo_set_font_size(cr, sizes[i]);
        cairo_move_to(cr, cx + ox[i], head_y + oy[i] + fy);
        cairo_show_text(cr, "z");
    }
}

static void roamer_draw(cairo_t *cr, const Roamer *r) {
    cairo_save(cr);

    double base_y = r->y + r->jump_y;
    cairo_translate(cr, r->x, base_y);

    /* flip if facing left */
    if (r->direction == -1) {
        cairo_translate(cr, CHAR_W, 0);
        cairo_scale(cr, -1, 1);
    }

    /* walking bounce & squish */
    double bounce = 0, sx = 1.0, sy = 1.0;
    if (r->state == ST_WALKING) {
        bounce = fabs(sin(r->walk_cycle)) * 3;
        sx = 1.0 + sin(r->walk_cycle * 2) * 0.03;
        sy = 1.0 - sin(r->walk_cycle * 2) * 0.03;
    }
    if (r->state == ST_JUMPING && r->jump_y > -2 && r->jump_vy > 0) {
        sx = 1.15; sy = 0.85;
    }
    cairo_translate(cr, CHAR_W / 2.0, CHAR_H);
    cairo_scale(cr, sx, sy);
    cairo_translate(cr, -CHAR_W / 2.0, -CHAR_H);

    /* shadow */
    {
        double ss = 1.0 - (fabs(r->jump_y) / 80.0) * 0.3;
        cairo_set_source_rgba(cr, 0, 0, 0, 0.15);
        cairo_save(cr);
        cairo_translate(cr, CHAR_W / 2.0, CHAR_H + 2);
        cairo_scale(cr, ss * 0.8, 0.2);
        cairo_arc(cr, 0, 0, CHAR_W / 2.0, 0, 2 * M_PI);
        cairo_fill(cr);
        cairo_restore(cr);
    }

    draw_feet(cr, r, bounce);
    draw_body(cr, r, bounce);
    draw_belly(cr, bounce);
    draw_face(cr, r, bounce);
    if (r->state == ST_SLEEPING)
        draw_sleep_z(cr, r, bounce);

    cairo_restore(cr);
}

/* ── X11 helpers ───────────────────────────────────────────────────── */

/*
 * Find a 32-bit ARGB visual for true transparency.
 * Falls back to the default visual if unavailable.
 */
static Visual *find_argb_visual(Display *dpy, int scr, int *out_depth) {
    XVisualInfo vinfo;
    if (XMatchVisualInfo(dpy, scr, 32, TrueColor, &vinfo)) {
        *out_depth = 32;
        return vinfo.visual;
    }
    *out_depth = DefaultDepth(dpy, scr);
    return DefaultVisual(dpy, scr);
}

/* ── main ──────────────────────────────────────────────────────────── */

int main(int argc, char **argv) {
    int daemon_mode = 0;

    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], "--daemon") == 0 || strcmp(argv[i], "-d") == 0) {
            daemon_mode = 1;
        } else if (strcmp(argv[i], "--stop") == 0 || strcmp(argv[i], "-s") == 0) {
            pid_t pid = read_pid_file();
            if (pid > 0) {
                if (kill(pid, SIGTERM) == 0) {
                    printf("Stopped roamer (PID %d)\n", pid);
                    remove_pid_file();
                } else {
                    perror("kill");
                    remove_pid_file(); /* stale */
                }
            } else {
                fprintf(stderr, "No roamer running (no PID file)\n");
            }
            return 0;
        } else if (strcmp(argv[i], "--help") == 0 || strcmp(argv[i], "-h") == 0) {
            printf("Usage: roamer [OPTIONS]\n"
                   "  --daemon, -d   Fork to background\n"
                   "  --stop,   -s   Stop a running daemon\n"
                   "  --help,   -h   Show this help\n");
            return 0;
        }
    }

    /* daemonize */
    if (daemon_mode) {
        pid_t pid = fork();
        if (pid < 0) { perror("fork"); return 1; }
        if (pid > 0) {
            printf("Roamer started in background (PID %d)\n", pid);
            return 0;
        }
        setsid();
        /* redirect stdio */
        if (!freopen("/dev/null", "r", stdin))  _exit(1);
        if (!freopen("/dev/null", "w", stdout)) _exit(1);
        if (!freopen("/dev/null", "w", stderr)) _exit(1);
    }

    /* signals */
    signal(SIGINT,  on_signal);
    signal(SIGTERM, on_signal);

    /* write PID file */
    write_pid_file();

    srand((unsigned)time(NULL) ^ getpid());

    /* open display */
    Display *dpy = XOpenDisplay(NULL);
    if (!dpy) {
        fprintf(stderr, "Cannot open X display\n");
        remove_pid_file();
        return 1;
    }

    int scr = DefaultScreen(dpy);
    g_screen_w = DisplayWidth(dpy, scr);
    int screen_h = DisplayHeight(dpy, scr);

    /* find 32-bit visual */
    int depth;
    Visual *vis = find_argb_visual(dpy, scr, &depth);

    /* colormap for 32-bit visual */
    Colormap cmap = XCreateColormap(dpy, RootWindow(dpy, scr), vis, AllocNone);

    /* create window */
    XSetWindowAttributes wa;
    memset(&wa, 0, sizeof(wa));
    wa.override_redirect = True;
    wa.colormap          = cmap;
    wa.background_pixel  = 0;  /* transparent black */
    wa.border_pixel      = 0;

    Window win = XCreateWindow(
        dpy, RootWindow(dpy, scr),
        0, screen_h - WIN_HEIGHT,           /* position: bottom edge */
        g_screen_w, WIN_HEIGHT,              /* size: full width, short height */
        0, depth, InputOutput, vis,
        CWOverrideRedirect | CWColormap | CWBackPixel | CWBorderPixel,
        &wa
    );

    /* set window type to DOCK so WMs keep it above & unmanaged */
    Atom wm_type      = XInternAtom(dpy, "_NET_WM_WINDOW_TYPE", False);
    Atom wm_type_dock = XInternAtom(dpy, "_NET_WM_WINDOW_TYPE_DOCK", False);
    XChangeProperty(dpy, win, wm_type, XA_ATOM, 32, PropModeReplace,
                    (unsigned char *)&wm_type_dock, 1);

    /* keep above */
    Atom wm_state = XInternAtom(dpy, "_NET_WM_STATE", False);
    Atom wm_above = XInternAtom(dpy, "_NET_WM_STATE_ABOVE", False);
    Atom wm_sticky = XInternAtom(dpy, "_NET_WM_STATE_STICKY", False);
    Atom states[] = { wm_above, wm_sticky };
    XChangeProperty(dpy, win, wm_state, XA_ATOM, 32, PropModeReplace,
                    (unsigned char *)states, 2);

    /* make click-through: empty input region */
    XserverRegion region = XFixesCreateRegion(dpy, NULL, 0);
    XFixesSetWindowShapeRegion(dpy, win, ShapeInput, 0, 0, region);
    XFixesDestroyRegion(dpy, region);

    /* don't show in taskbar / pager */
    Atom wm_skip_taskbar = XInternAtom(dpy, "_NET_WM_STATE_SKIP_TASKBAR", False);
    Atom wm_skip_pager   = XInternAtom(dpy, "_NET_WM_STATE_SKIP_PAGER", False);
    Atom skip_states[] = { wm_skip_taskbar, wm_skip_pager };
    XChangeProperty(dpy, win, wm_state, XA_ATOM, 32, PropModeAppend,
                    (unsigned char *)skip_states, 2);

    XStoreName(dpy, win, "Roamer");
    XMapWindow(dpy, win);
    XFlush(dpy);

    /* cairo surface on the window */
    XRenderPictFormat *fmt = XRenderFindVisualFormat(dpy, vis);
    cairo_surface_t *surface = cairo_xlib_surface_create_with_xrender_format(
        dpy, win, ScreenOfDisplay(dpy, scr), fmt, g_screen_w, WIN_HEIGHT);
    cairo_t *cr = cairo_create(surface);

    /* init roamer */
    Roamer roamer;
    roamer_init(&roamer, WIN_HEIGHT - CHAR_H - 4);

    int x11_fd = ConnectionNumber(dpy);

    /* ── main loop ─────────────────────────────────────────────────── */
    while (!g_quit) {
        /* drain X events */
        while (XPending(dpy)) {
            XEvent ev;
            XNextEvent(dpy, &ev);
            /* we don't need to handle any events */
        }

        /* update & draw */
        roamer_update(&roamer);

        /* clear */
        cairo_set_operator(cr, CAIRO_OPERATOR_SOURCE);
        cairo_set_source_rgba(cr, 0, 0, 0, 0);
        cairo_paint(cr);

        /* draw */
        cairo_set_operator(cr, CAIRO_OPERATOR_OVER);
        roamer_draw(cr, &roamer);

        cairo_surface_flush(surface);
        XFlush(dpy);

        /* sleep until next frame using select() */
        {
            struct timeval tv;
            tv.tv_sec  = 0;
            tv.tv_usec = FRAME_US;
            fd_set fds;
            FD_ZERO(&fds);
            FD_SET(x11_fd, &fds);
            select(x11_fd + 1, &fds, NULL, NULL, &tv);
        }
    }

    /* cleanup */
    cairo_destroy(cr);
    cairo_surface_destroy(surface);
    XFreeColormap(dpy, cmap);
    XDestroyWindow(dpy, win);
    XCloseDisplay(dpy);
    remove_pid_file();

    return 0;
}
