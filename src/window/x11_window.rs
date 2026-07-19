use crate::socket::SocketServer;
use cairo;
use cairo_sys;
use std::ffi::CString;
use std::ptr;
use x11::xfixes;
use x11::xlib;
use x11::xrender;

pub const SHAPE_INPUT: i32 = 2;
pub const SHAPE_SET: i32 = 0;
pub const UNSORTED: i32 = 0;

pub struct X11Window {
    pub dpy: *mut xlib::Display,
    pub win: xlib::Window,
    pub screen_width: i32,
    pub screen_height: i32,
    pub cmap: xlib::Colormap,
    pub surface: cairo::Surface,
    pub cr: cairo::Context,
    pub back_surface: cairo::ImageSurface,
    pub back_cr: cairo::Context,
    pub socket_server: SocketServer,
}

impl X11Window {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let dpy = xlib::XOpenDisplay(ptr::null());
            if dpy.is_null() {
                return Err("Cannot open X display".to_string());
            }

            let scr = xlib::XDefaultScreen(dpy);
            let screen_width = xlib::XDisplayWidth(dpy, scr);
            let screen_height = xlib::XDisplayHeight(dpy, scr);

            // Find 32-bit ARGB visual
            let (vis, depth) = find_argb_visual(dpy, scr);

            // Create colormap
            let root = xlib::XRootWindow(dpy, scr);
            let cmap = xlib::XCreateColormap(dpy, root, vis, xlib::AllocNone);

            // Set window attributes
            let mut wa = std::mem::zeroed::<xlib::XSetWindowAttributes>();
            wa.override_redirect = xlib::True;
            wa.colormap = cmap;
            wa.background_pixel = 0;
            wa.border_pixel = 0;

            let mask = xlib::CWOverrideRedirect
                | xlib::CWColormap
                | xlib::CWBackPixel
                | xlib::CWBorderPixel;
            let win = xlib::XCreateWindow(
                dpy,
                root,
                0,
                0,
                screen_width as u32,
                screen_height as u32,
                0,
                depth,
                xlib::InputOutput as u32,
                vis,
                mask,
                &mut wa,
            );

            // Window type: DOCK (always on top, unmanaged)
            let wm_type = xlib::XInternAtom(
                dpy,
                CString::new("_NET_WM_WINDOW_TYPE").unwrap().as_ptr(),
                xlib::False,
            );
            let wm_type_dock = xlib::XInternAtom(
                dpy,
                CString::new("_NET_WM_WINDOW_TYPE_DOCK").unwrap().as_ptr(),
                xlib::False,
            );
            xlib::XChangeProperty(
                dpy,
                win,
                wm_type,
                xlib::XA_ATOM,
                32,
                xlib::PropModeReplace,
                &wm_type_dock as *const _ as *const u8,
                1,
            );

            // Keep above + sticky
            let wm_state = xlib::XInternAtom(
                dpy,
                CString::new("_NET_WM_STATE").unwrap().as_ptr(),
                xlib::False,
            );
            let wm_above = xlib::XInternAtom(
                dpy,
                CString::new("_NET_WM_STATE_ABOVE").unwrap().as_ptr(),
                xlib::False,
            );
            let wm_sticky = xlib::XInternAtom(
                dpy,
                CString::new("_NET_WM_STATE_STICKY").unwrap().as_ptr(),
                xlib::False,
            );
            let states = [wm_above, wm_sticky];
            xlib::XChangeProperty(
                dpy,
                win,
                wm_state,
                xlib::XA_ATOM,
                32,
                xlib::PropModeReplace,
                states.as_ptr() as *const u8,
                2,
            );

            // Skip taskbar / pager
            let wm_skip_tb = xlib::XInternAtom(
                dpy,
                CString::new("_NET_WM_STATE_SKIP_TASKBAR").unwrap().as_ptr(),
                xlib::False,
            );
            let wm_skip_pg = xlib::XInternAtom(
                dpy,
                CString::new("_NET_WM_STATE_SKIP_PAGER").unwrap().as_ptr(),
                xlib::False,
            );
            let skip = [wm_skip_tb, wm_skip_pg];
            xlib::XChangeProperty(
                dpy,
                win,
                wm_state,
                xlib::XA_ATOM,
                32,
                xlib::PropModeAppend,
                skip.as_ptr() as *const u8,
                2,
            );

            // Set WM_CLASS for proper identification
            let class_hints_ptr = xlib::XAllocClassHint();
            if !class_hints_ptr.is_null() {
                let res_name = CString::new("roamer").unwrap();
                let res_class = CString::new("Roamer").unwrap();
                (*class_hints_ptr).res_name = res_name.as_ptr() as *mut std::ffi::c_char;
                (*class_hints_ptr).res_class = res_class.as_ptr() as *mut std::ffi::c_char;
                xlib::XSetClassHint(dpy, win, class_hints_ptr);
                xlib::XFree(class_hints_ptr as *mut libc::c_void);
            }

            // Initial click-through: empty input shape
            let region = xfixes::XFixesCreateRegion(dpy, ptr::null_mut(), 0);
            xfixes::XFixesSetWindowShapeRegion(dpy, win, SHAPE_INPUT, 0, 0, region);
            xfixes::XFixesDestroyRegion(dpy, region);

            xlib::XStoreName(dpy, win, CString::new("Roamer").unwrap().as_ptr());
            xlib::XSelectInput(
                dpy,
                win,
                xlib::EnterWindowMask | xlib::LeaveWindowMask | xlib::ButtonPressMask,
            );
            xlib::XMapWindow(dpy, win);
            xlib::XFlush(dpy);

            // Create Cairo surface for X11 Window
            let screen = xlib::XScreenOfDisplay(dpy, scr);
            let fmt = xrender::XRenderFindVisualFormat(dpy, vis);
            let raw_surface = cairo_xlib_surface_create_with_xrender_format(
                dpy,
                win,
                screen,
                fmt,
                screen_width,
                screen_height,
            );

            let surface = cairo::Surface::from_raw_full(raw_surface)
                .map_err(|e| format!("Failed to create Cairo surface: {:?}", e))?;
            let cr = cairo::Context::new(&surface)
                .map_err(|e| format!("Failed to create Cairo context: {:?}", e))?;

            // Create offscreen back buffer
            let back_surface =
                cairo::ImageSurface::create(cairo::Format::ARgb32, screen_width, screen_height)
                    .map_err(|e| format!("Failed to create back buffer surface: {:?}", e))?;
            let back_cr = cairo::Context::new(&back_surface)
                .map_err(|e| format!("Failed to create back buffer context: {:?}", e))?;

            // Initialize UNIX domain socket server
            let socket_server = SocketServer::new()?;

            Ok(Self {
                dpy,
                win,
                screen_width,
                screen_height,
                cmap,
                surface,
                cr,
                back_surface,
                back_cr,
                socket_server,
            })
        }
    }
}

impl Drop for X11Window {
    fn drop(&mut self) {
        unsafe {
            xlib::XFreeColormap(self.dpy, self.cmap);
            xlib::XDestroyWindow(self.dpy, self.win);
            xlib::XCloseDisplay(self.dpy);
        }
    }
}

pub(crate) unsafe fn find_argb_visual(
    dpy: *mut xlib::Display,
    scr: i32,
) -> (*mut xlib::Visual, i32) {
    unsafe {
        let mut vinfo = std::mem::zeroed::<xlib::XVisualInfo>();
        if xlib::XMatchVisualInfo(dpy, scr, 32, xlib::TrueColor, &mut vinfo) != 0 {
            (vinfo.visual, 32)
        } else {
            (
                xlib::XDefaultVisual(dpy, scr),
                xlib::XDefaultDepth(dpy, scr),
            )
        }
    }
}

#[link(name = "cairo")]
unsafe extern "C" {
    pub fn cairo_xlib_surface_create_with_xrender_format(
        dpy: *mut xlib::Display,
        drawable: xlib::Drawable,
        screen: *mut xlib::Screen,
        format: *mut xrender::XRenderPictFormat,
        width: libc::c_int,
        height: libc::c_int,
    ) -> *mut cairo_sys::cairo_surface_t;
}
