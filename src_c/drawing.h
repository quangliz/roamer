/*
 * drawing.h — Drawing function declarations.
 */
#pragma once

#include "roamer.h"

typedef struct {
    int active;
    double bubble_x, bubble_y, bubble_w, bubble_h;
    double text_x, text_y, text_w, line_h;
    double close_x, close_y, close_w, close_h;
    double continue_x, continue_y, continue_w, continue_h;
} SpeechLayout;

void roamer_get_speech_layout(cairo_t *cr, const Roamer *r, int screen_width,
                              SpeechLayout *layout);
void roamer_draw(cairo_t *cr, const Roamer *r, int screen_width);
