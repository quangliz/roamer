use x11::xlib;
use crate::state::{Roamer, CHAR_W, CHAR_H};
use crate::drawing::SpeechLayout;

pub const SHAPE_INPUT: i32 = 2;
pub const SHAPE_SET: i32 = 0;
pub const UNSORTED: i32 = 0;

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

pub unsafe fn update_input_shape(
    dpy: *mut xlib::Display,
    win: xlib::Window,
    r: &Roamer,
    speech: &SpeechLayout,
) {
    let mut rects = unsafe { [std::mem::zeroed::<xlib::XRectangle>(); 3] };
    let mut rect_count = 1;

    rects[0].x = r.x as i16;
    rects[0].y = (r.y + r.jump_y) as i16;
    rects[0].width = CHAR_W as u16;
    rects[0].height = CHAR_H as u16;

    if speech.active {
        rects[rect_count].x = speech.close_x as i16;
        rects[rect_count].y = speech.close_y as i16;
        rects[rect_count].width = speech.close_w as u16;
        rects[rect_count].height = speech.close_h as u16;
        rect_count += 1;

        rects[rect_count].x = speech.continue_x as i16;
        rects[rect_count].y = speech.continue_y as i16;
        rects[rect_count].width = speech.continue_w as u16;
        rects[rect_count].height = speech.continue_h as u16;
        rect_count += 1;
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
            rect_count as i32,
            SHAPE_SET,
            UNSORTED,
        );
    }
}
