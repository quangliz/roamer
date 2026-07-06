/*
 * window.h — X11 window types and declarations.
 */
#pragma once

#include "roamer.h"

typedef struct {
    Display         *dpy;
    Window           win;
    int              screen_width;
    int              screen_height;
    cairo_surface_t *surface;      /* window surface (front) */
    cairo_t         *cr;           /* window context (front) */
    cairo_surface_t *back_surface; /* off-screen buffer (back) */
    cairo_t         *back_cr;      /* off-screen context (back) */
    Colormap         cmap;
    int              socket_fd;    /* Unix domain socket listener */
    int              client_fd;    /* Currently connected agent client */
    char             socket_path[512]; /* Resolved socket path */
} RoamerWindow;

int  window_init(RoamerWindow *w);
void window_run(RoamerWindow *w, Roamer *r);
void window_cleanup(RoamerWindow *w);
void window_request_quit(void);
