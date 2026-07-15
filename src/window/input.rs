use crate::drawing::SpeechLayout;
use crate::state::{CHAR_H, CHAR_W, Roamer};
use x11::xlib;

pub const SHAPE_INPUT: i32 = 2;
pub const SHAPE_SET: i32 = 0;
pub const UNSORTED: i32 = 0;
const ALPHA_THRESHOLD: u8 = 12;

#[link(name = "Xext")]
unsafe extern "C" {
    pub fn XShapeCombineRectangles(
        display: *mut xlib::Display,
        dest: xlib::Window,
        dest_kind: libc::c_int,
        x_off: libc::c_int,
        y_off: libc::c_int,
        rectangles: *mut xlib::XRectangle,
        n_rectangles: libc::c_int,
        op: libc::c_int,
        ordering: libc::c_int,
    );
}

#[derive(Clone, PartialEq)]
struct InputShapeState {
    x0: i32,
    y0: i32,
    tick: i32,
    state_timer: i32,
    state: crate::state::RoamerState,
    emote_slug: String,
    speech_active: bool,
    speech_close: (i32, i32, i32, i32),
    speech_continue: (i32, i32, i32, i32),
}

thread_local! {
    static LAST_INPUT_SHAPE: std::cell::RefCell<Option<InputShapeState>> = std::cell::RefCell::new(None);
}

/// Updates the X11 input shape to match the sprite and active bubble controls.
///
/// # Safety
///
/// `dpy` must be a valid, open Xlib display pointer, and `win` must be a live
/// window created on that display. The caller must ensure Xlib access remains
/// serialized with any other thread using the same display.
pub unsafe fn update_input_shape(
    dpy: *mut xlib::Display,
    win: xlib::Window,
    r: &Roamer,
    speech: &SpeechLayout,
    surface: &cairo::ImageSurface,
) {
    let x0 = r.x.round().max(0.0) as i32;
    let y0 = (r.y + r.jump_y).round().max(0.0) as i32;
    let current_state = InputShapeState {
        x0,
        y0,
        tick: r.tick,
        state_timer: r.state_timer,
        state: r.state,
        emote_slug: r.emote_slug.clone(),
        speech_active: speech.active,
        speech_close: (
            speech.close_x.round() as i32,
            speech.close_y.round() as i32,
            speech.close_w.round() as i32,
            speech.close_h.round() as i32,
        ),
        speech_continue: (
            speech.continue_x.round() as i32,
            speech.continue_y.round() as i32,
            speech.continue_w.round() as i32,
            speech.continue_h.round() as i32,
        ),
    };

    let should_update = LAST_INPUT_SHAPE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if Some(&current_state) == cache.as_ref() {
            false
        } else {
            *cache = Some(current_state);
            true
        }
    });

    if !should_update {
        return;
    }

    let mut rects = mascot_alpha_rects(surface, r);

    if speech.active {
        push_rect(
            &mut rects,
            speech.close_x,
            speech.close_y,
            speech.close_w,
            speech.close_h,
        );
        push_rect(
            &mut rects,
            speech.continue_x,
            speech.continue_y,
            speech.continue_w,
            speech.continue_h,
        );
    }

    // Call FFI X11 Shape combine
    unsafe {
        XShapeCombineRectangles(
            dpy,
            win,
            SHAPE_INPUT,
            0,
            0,
            rects.as_mut_ptr(),
            rects.len() as i32,
            SHAPE_SET,
            UNSORTED,
        );
    }
}

fn mascot_alpha_rects(surface: &cairo::ImageSurface, r: &Roamer) -> Vec<xlib::XRectangle> {
    let x0 = r.x.round().max(0.0) as i32;
    let y0 = (r.y + r.jump_y).round().max(0.0) as i32;
    let x1 = (x0 + CHAR_W).min(surface.width());
    let y1 = (y0 + CHAR_H).min(surface.height());
    if x0 >= x1 || y0 >= y1 {
        return Vec::new();
    }

    let stride = surface.stride() as usize;
    let mut rects = Vec::new();
    let _ = surface.with_data(|data| {
        for y in y0..y1 {
            let mut run_start: Option<i32> = None;
            for x in x0..x1 {
                let alpha = pixel_alpha(data, stride, x, y);
                if alpha > ALPHA_THRESHOLD {
                    if run_start.is_none() {
                        run_start = Some(x);
                    }
                } else if let Some(start) = run_start.take() {
                    push_pixel_run(&mut rects, start, y, x - start);
                }
            }
            if let Some(start) = run_start {
                push_pixel_run(&mut rects, start, y, x1 - start);
            }
        }
    });
    rects
}

fn pixel_alpha(data: &[u8], stride: usize, x: i32, y: i32) -> u8 {
    let offset = y as usize * stride + x as usize * 4;
    let Some(bytes) = data.get(offset..offset + 4) else {
        return 0;
    };
    (u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) >> 24) as u8
}

fn push_pixel_run(rects: &mut Vec<xlib::XRectangle>, x: i32, y: i32, width: i32) {
    if width <= 0 {
        return;
    }

    for last in rects.iter_mut().rev().take(10) {
        if last.x == x as i16
            && last.width == width as u16
            && last.y as i32 + last.height as i32 == y
            && last.height < u16::MAX
        {
            last.height += 1;
            return;
        }
    }

    rects.push(xlib::XRectangle {
        x: x as i16,
        y: y as i16,
        width: width as u16,
        height: 1,
    });
}

fn push_rect(rects: &mut Vec<xlib::XRectangle>, x: f64, y: f64, w: f64, h: f64) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    rects.push(xlib::XRectangle {
        x: x.round() as i16,
        y: y.round() as i16,
        width: w.round() as u16,
        height: h.round() as u16,
    });
}

#[cfg(test)]
mod tests {
    use super::{mascot_alpha_rects, pixel_alpha};
    use crate::state::Roamer;

    #[test]
    fn extracts_visible_alpha_runs_inside_mascot_bounds() {
        let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 160, 160).unwrap();
        {
            let cr = cairo::Context::new(&surface).unwrap();
            cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
            cr.rectangle(20.0, 30.0, 4.0, 2.0);
            let _ = cr.fill();
        }

        let mut r = Roamer::new(0.0);
        r.x = 0.0;
        r.y = 0.0;
        let rects = mascot_alpha_rects(&surface, &r);
        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0].x, 20);
        assert_eq!(rects[0].y, 30);
        assert_eq!(rects[0].width, 4);
        assert_eq!(rects[0].height, 2);

        let stride = surface.stride() as usize;
        let data = surface.data().unwrap();
        assert_eq!(pixel_alpha(&data, stride, 20, 30), 255);
    }

    #[test]
    fn merges_disjoint_vertical_runs() {
        let mut rects = Vec::new();
        // Row 0
        super::push_pixel_run(&mut rects, 10, 0, 5); // left leg
        super::push_pixel_run(&mut rects, 30, 0, 5); // right leg

        // Row 1
        super::push_pixel_run(&mut rects, 10, 1, 5); // left leg cont.
        super::push_pixel_run(&mut rects, 30, 1, 5); // right leg cont.

        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0].height, 2);
        assert_eq!(rects[1].height, 2);
    }
}
