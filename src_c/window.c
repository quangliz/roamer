/*
 * window.c — X11 window setup, main loop, and teardown.
 */
#include "window.h"
#include "drawing.h"

/* ── quit flag (only mutable global) ──────────────────────────────── */

static volatile sig_atomic_t g_quit = 0;

void window_request_quit(void) {
    g_quit = 1;
}

#include <sys/socket.h>
#include <sys/un.h>
#include <fcntl.h>
#include <unistd.h>
#include <sys/stat.h>
#include <glib.h>
#include <pthread.h>

/* ── helpers ───────────────────────────────────────────────────────── */

static int set_nonblocking(int fd) {
    int flags = fcntl(fd, F_GETFL, 0);
    if (flags == -1) return -1;
    return fcntl(fd, F_SETFL, flags | O_NONBLOCK);
}

static int point_in_rect(int x, int y, double rx, double ry, double rw, double rh) {
    return x >= (int)rx && x <= (int)(rx + rw) &&
           y >= (int)ry && y <= (int)(ry + rh);
}

static void launch_roamer_ask(void) {
    char cmd[512];
    const char *home = getenv("HOME");
    snprintf(cmd, sizeof(cmd), "%s/.roamer/bin/roamer-ask &", home ? home : "/usr/local/bin");
    if (system(cmd) == -1) {
        perror("system");
    }
}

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

/* ── init ──────────────────────────────────────────────────────────── */

int window_init(RoamerWindow *w) {
    memset(w, 0, sizeof(*w));

    w->dpy = XOpenDisplay(NULL);
    if (!w->dpy) {
        fprintf(stderr, "Cannot open X display\n");
        return -1;
    }

    int scr = DefaultScreen(w->dpy);
    w->screen_width  = DisplayWidth(w->dpy, scr);
    w->screen_height = DisplayHeight(w->dpy, scr);

    /* find 32-bit visual */
    int depth;
    Visual *vis = find_argb_visual(w->dpy, scr, &depth);

    /* colormap for 32-bit visual */
    w->cmap = XCreateColormap(w->dpy, RootWindow(w->dpy, scr), vis, AllocNone);

    /* create window */
    XSetWindowAttributes wa;
    memset(&wa, 0, sizeof(wa));
    wa.override_redirect = True;
    wa.colormap          = w->cmap;
    wa.background_pixel  = 0;
    wa.border_pixel      = 0;

    w->win = XCreateWindow(
        w->dpy, RootWindow(w->dpy, scr),
        0, 0,
        w->screen_width, w->screen_height,
        0, depth, InputOutput, vis,
        CWOverrideRedirect | CWColormap | CWBackPixel | CWBorderPixel,
        &wa
    );

    /* window type: DOCK (always on top, unmanaged) */
    Atom wm_type      = XInternAtom(w->dpy, "_NET_WM_WINDOW_TYPE", False);
    Atom wm_type_dock = XInternAtom(w->dpy, "_NET_WM_WINDOW_TYPE_DOCK", False);
    XChangeProperty(w->dpy, w->win, wm_type, XA_ATOM, 32, PropModeReplace,
                    (unsigned char *)&wm_type_dock, 1);

    /* keep above + sticky */
    Atom wm_state  = XInternAtom(w->dpy, "_NET_WM_STATE", False);
    Atom wm_above  = XInternAtom(w->dpy, "_NET_WM_STATE_ABOVE", False);
    Atom wm_sticky = XInternAtom(w->dpy, "_NET_WM_STATE_STICKY", False);
    Atom states[] = { wm_above, wm_sticky };
    XChangeProperty(w->dpy, w->win, wm_state, XA_ATOM, 32, PropModeReplace,
                    (unsigned char *)states, 2);

    /* skip taskbar / pager */
    Atom wm_skip_tb = XInternAtom(w->dpy, "_NET_WM_STATE_SKIP_TASKBAR", False);
    Atom wm_skip_pg = XInternAtom(w->dpy, "_NET_WM_STATE_SKIP_PAGER", False);
    Atom skip[] = { wm_skip_tb, wm_skip_pg };
    XChangeProperty(w->dpy, w->win, wm_state, XA_ATOM, 32, PropModeAppend,
                    (unsigned char *)skip, 2);

    /* click-through: empty input region */
    XserverRegion region = XFixesCreateRegion(w->dpy, NULL, 0);
    XFixesSetWindowShapeRegion(w->dpy, w->win, ShapeInput, 0, 0, region);
    XFixesDestroyRegion(w->dpy, region);

    XStoreName(w->dpy, w->win, "Roamer");
    XSelectInput(w->dpy, w->win, EnterWindowMask | LeaveWindowMask | ButtonPressMask);
    XMapWindow(w->dpy, w->win);
    XFlush(w->dpy);

    /* cairo surface — front buffer (window) */
    XRenderPictFormat *fmt = XRenderFindVisualFormat(w->dpy, vis);
    w->surface = cairo_xlib_surface_create_with_xrender_format(
        w->dpy, w->win, ScreenOfDisplay(w->dpy, scr), fmt,
        w->screen_width, w->screen_height);
    w->cr = cairo_create(w->surface);

    /* back buffer (off-screen image) for double buffering */
    w->back_surface = cairo_image_surface_create(
        CAIRO_FORMAT_ARGB32, w->screen_width, w->screen_height);
    w->back_cr = cairo_create(w->back_surface);

    /* Unix socket setup */
    const char *home = getenv("HOME");
    char dir[512];
    snprintf(dir, sizeof(dir), "%s/.roamer", home ? home : "/tmp");
    mkdir(dir, 0755);

    snprintf(w->socket_path, sizeof(w->socket_path), "%s/.roamer/roamer.sock", home ? home : "/tmp");
    unlink(w->socket_path);

    int sock_fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (sock_fd == -1) {
        perror("socket");
        return -1;
    }
    if (set_nonblocking(sock_fd) == -1) {
        perror("set_nonblocking");
        close(sock_fd);
        return -1;
    }
    struct sockaddr_un addr;
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    strncpy(addr.sun_path, w->socket_path, sizeof(addr.sun_path) - 1);
    if (bind(sock_fd, (struct sockaddr *)&addr, sizeof(addr)) == -1) {
        perror("bind");
        close(sock_fd);
        return -1;
    }
    if (listen(sock_fd, 5) == -1) {
        perror("listen");
        close(sock_fd);
        unlink(w->socket_path);
        return -1;
    }
    w->socket_fd = sock_fd;
    w->client_fd = -1;

    return 0;
}

static void *music_monitor_thread(void *arg) {
    Roamer *r = (Roamer *)arg;
    while (1) {
        FILE *fp = popen("busctl --user list 2>/dev/null | grep org.mpris.MediaPlayer2 | awk '{print $1}' | while read -r service; do "
                         "if busctl --user get-property \"$service\" /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2.Player PlaybackStatus 2>/dev/null | grep -q \"Playing\"; then "
                         "echo \"1\"; exit 0; fi; done; echo \"0\"", "r");
        if (fp) {
            char val[16] = {0};
            if (fgets(val, sizeof(val), fp)) {
                r->music_playing = (val[0] == '1');
            }
            pclose(fp);
        }
        sleep(2);
    }
    return NULL;
}

/* ── main loop ─────────────────────────────────────────────────────── */

void window_run(RoamerWindow *w, Roamer *r) {
    int x11_fd = ConnectionNumber(w->dpy);
    char buf[16384];
    int buf_len = 0;

    /* Start background music playback monitor */
    pthread_t music_tid;
    if (pthread_create(&music_tid, NULL, music_monitor_thread, r) == 0) {
        pthread_detach(music_tid);
    }

    while (!g_quit) {
        /* drain X events */
        while (XPending(w->dpy)) {
            XEvent ev;
            XNextEvent(w->dpy, &ev);
            if (ev.type == EnterNotify) {
                XCrossingEvent *cross = &ev.xcrossing;
                if (point_in_rect(cross->x, cross->y, r->x, r->y + r->jump_y, CHAR_W, CHAR_H) &&
                    (r->state == ST_WALKING || r->state == ST_IDLE ||
                     r->state == ST_LOOKING || r->state == ST_SITTING ||
                     r->state == ST_SLEEPING)) {
                    roamer_set_agent_state(r, ST_HOVER);
                }
            } else if (ev.type == LeaveNotify) {
                if (r->state == ST_HOVER) {
                    roamer_set_agent_state(r, ST_WALKING);
                }
            } else if (ev.type == ButtonPress) {
                XButtonEvent *btn = &ev.xbutton;
                SpeechLayout speech;
                roamer_get_speech_layout(w->back_cr, r, w->screen_width, &speech);
                if (speech.active && point_in_rect(btn->x, btn->y,
                        speech.close_x, speech.close_y, speech.close_w, speech.close_h)) {
                    roamer_clear_speech(r);
                } else if (speech.active && point_in_rect(btn->x, btn->y,
                        speech.continue_x, speech.continue_y,
                        speech.continue_w, speech.continue_h)) {
                    roamer_clear_speech(r);
                    launch_roamer_ask();
                }
            }
        }

        /* update */
        roamer_update(r, w->screen_width);

        /* update input shape to match the roamer and speech controls */
        XRectangle rects[3];
        int rect_count = 1;
        rects[0].x = (short)r->x;
        rects[0].y = (short)(r->y + r->jump_y);
        rects[0].width = CHAR_W;
        rects[0].height = CHAR_H;

        SpeechLayout speech;
        roamer_get_speech_layout(w->back_cr, r, w->screen_width, &speech);
        if (speech.active) {
            rects[rect_count].x = (short)speech.close_x;
            rects[rect_count].y = (short)speech.close_y;
            rects[rect_count].width = (unsigned short)speech.close_w;
            rects[rect_count].height = (unsigned short)speech.close_h;
            rect_count++;
            rects[rect_count].x = (short)speech.continue_x;
            rects[rect_count].y = (short)speech.continue_y;
            rects[rect_count].width = (unsigned short)speech.continue_w;
            rects[rect_count].height = (unsigned short)speech.continue_h;
            rect_count++;
        }
        XShapeCombineRectangles(w->dpy, w->win, ShapeInput, 0, 0, rects, rect_count, ShapeSet, Unsorted);

        /* draw to back buffer (off-screen) */
        cairo_set_operator(w->back_cr, CAIRO_OPERATOR_SOURCE);
        cairo_set_source_rgba(w->back_cr, 0, 0, 0, 0);
        cairo_paint(w->back_cr);
        cairo_set_operator(w->back_cr, CAIRO_OPERATOR_OVER);
        roamer_draw(w->back_cr, r, w->screen_width);

        /* blit back buffer → window in one shot (no flicker) */
        cairo_set_operator(w->cr, CAIRO_OPERATOR_SOURCE);
        cairo_set_source_surface(w->cr, w->back_surface, 0, 0);
        cairo_paint(w->cr);

        cairo_surface_flush(w->surface);
        XFlush(w->dpy);

        /* sleep until next frame or socket activity */
        struct timeval tv;
        tv.tv_sec  = 0;
        tv.tv_usec = FRAME_US;
        
        fd_set fds;
        FD_ZERO(&fds);
        FD_SET(x11_fd, &fds);
        FD_SET(w->socket_fd, &fds);
        
        int max_fd = (x11_fd > w->socket_fd) ? x11_fd : w->socket_fd;
        if (w->client_fd != -1) {
            FD_SET(w->client_fd, &fds);
            if (w->client_fd > max_fd) max_fd = w->client_fd;
        }

        int select_ret = select(max_fd + 1, &fds, NULL, NULL, &tv);
        if (select_ret > 0) {
            /* Check new connections */
            if (FD_ISSET(w->socket_fd, &fds)) {
                int client_fd = accept(w->socket_fd, NULL, NULL);
                if (client_fd != -1) {
                    if (w->client_fd != -1) close(w->client_fd);
                    w->client_fd = client_fd;
                    set_nonblocking(w->client_fd);
                    buf_len = 0; /* Reset parse buffer */
                }
            }
            /* Check client commands */
            if (w->client_fd != -1 && FD_ISSET(w->client_fd, &fds)) {
                char read_buf[1024];
                int n = read(w->client_fd, read_buf, sizeof(read_buf) - 1);
                if (n <= 0) {
                    close(w->client_fd);
                    w->client_fd = -1;
                } else {
                    read_buf[n] = '\0';
                    for (int i = 0; i < n; i++) {
                        if (read_buf[i] == '\n') {
                            buf[buf_len] = '\0';
                              if (strncmp(buf, "STATE ", 6) == 0) {
                                  const char *state_str = buf + 6;
                                  enum RoamerState new_state = r->state;
                                  if (strcmp(state_str, "thinking") == 0)      new_state = ST_THINKING;
                                  else if (strcmp(state_str, "looping") == 0)  new_state = ST_LOOPING;
                                  else if (strcmp(state_str, "streaming") == 0) new_state = ST_STREAMING;
                                  else if (strcmp(state_str, "done") == 0)     new_state = ST_DONE;
                                  else if (strcmp(state_str, "idle") == 0)     new_state = ST_WALKING;

                                  if (new_state != r->state) {
                                      roamer_set_agent_state(r, new_state);
                                  }
                              } else if (strncmp(buf, "MUSIC ", 6) == 0) {
                                 r->music_playing = atoi(buf + 6);
                             } else if (strncmp(buf, "TEXT ", 5) == 0) {
                                const char *hex = buf + 5;
                                int hex_len = strlen(hex);
                                int text_len = 0;
                                for (int i = 0; i < hex_len && text_len < (int)sizeof(r->speech_text) - 1; i += 2) {
                                    char high = hex[i];
                                    char low = hex[i+1];
                                    if (!low) break;
                                    int h = (high >= 'a') ? (high - 'a' + 10) : ((high >= 'A') ? (high - 'A' + 10) : (high - '0'));
                                    int l = (low >= 'a') ? (low - 'a' + 10) : ((low >= 'A') ? (low - 'A' + 10) : (low - '0'));
                                    r->speech_text[text_len++] = (char)((h << 4) | l);
                                }
                                r->speech_text[text_len] = '\0';
                                if (!g_utf8_validate(r->speech_text, -1, NULL)) {
                                    const char *valid_end = r->speech_text;
                                    g_utf8_validate(r->speech_text, -1, &valid_end);
                                    r->speech_text[valid_end - r->speech_text] = '\0';
                                }
                                r->speech_active = 1;
                                r->speech_timer = SPEECH_TIMER;
                                if (r->state != ST_THINKING &&
                                    r->state != ST_LOOPING &&
                                    r->state != ST_STREAMING &&
                                    r->state != ST_DONE) {
                                    roamer_set_agent_state(r, ST_SPEAKING);
                                }
                            }
                            buf_len = 0;
                        } else {
                            if (buf_len < (int)sizeof(buf) - 1) {
                                buf[buf_len++] = read_buf[i];
                            }
                        }
                    }
                }
            }
        }
    }
}

/* ── cleanup ───────────────────────────────────────────────────────── */

void window_cleanup(RoamerWindow *w) {
    if (w->client_fd != -1) close(w->client_fd);
    if (w->socket_fd != -1) {
        close(w->socket_fd);
        unlink(w->socket_path);
    }
    if (w->back_cr)      cairo_destroy(w->back_cr);
    if (w->back_surface) cairo_surface_destroy(w->back_surface);
    if (w->cr)           cairo_destroy(w->cr);
    if (w->surface)      cairo_surface_destroy(w->surface);
    if (w->dpy) {
        XFreeColormap(w->dpy, w->cmap);
        XDestroyWindow(w->dpy, w->win);
        XCloseDisplay(w->dpy);
    }
}
