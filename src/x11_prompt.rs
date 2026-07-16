use std::ffi::CString;
use std::os::raw::{c_char, c_int, c_ulong};
use std::ptr;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use cairo::{Context, Operator, Surface};
use pangocairo::functions::show_layout;
use x11::{keysym, xlib, xrender};

use crate::drawing::text::create_text_layout;
use crate::policy::RunMode;
use crate::prompt::{ApprovalRequest, PromptAnswer, PromptOptions};
use crate::window::x11_window::{cairo_xlib_surface_create_with_xrender_format, find_argb_visual};

const PROMPT_WIDTH: i32 = 430;
const PROMPT_HEIGHT: i32 = 46;
const APPROVAL_WIDTH: i32 = 600;
const APPROVAL_MAX_CHARS: usize = 3_000;
const MAX_INPUT_CHARS: usize = 4_096;

const BG: (f64, f64, f64, f64) = (0.0, 0.0, 0.0, 0.90);
const ACCENT: (f64, f64, f64, f64) = (0.87, 0.53, 0.43, 0.96);

pub(crate) fn collect(options: &PromptOptions) -> Result<Option<PromptAnswer>> {
    let mut window = NativeWindow::new(PROMPT_WIDTH, PROMPT_HEIGHT, "Roamer prompt")?;
    let mut input = InputBuffer::default();
    let mut mode = options.initial_mode;
    window.draw_prompt(options, &input, mode)?;

    loop {
        let mut event = window
            .next_event(None)?
            .ok_or_else(|| anyhow!("X11 prompt event loop ended unexpectedly"))?;
        if unsafe { xlib::XFilterEvent(&mut event, window.win) } != 0 {
            continue;
        }
        match event.get_type() {
            xlib::Expose => window.draw_prompt(options, &input, mode)?,
            xlib::KeyPress => {
                let key = unsafe { event.key };
                let lookup = window.lookup_key(key);
                match lookup.keysym as u32 {
                    keysym::XK_Return | keysym::XK_KP_Enter => {
                        let text = input.text().trim().to_string();
                        if !text.is_empty() {
                            // Destroying the native window happens before the
                            // returned prompt can start any model work.
                            window.hide();
                            return Ok(Some(PromptAnswer { text, mode }));
                        }
                    }
                    keysym::XK_Escape => {
                        window.hide();
                        return Ok(None);
                    }
                    keysym::XK_BackSpace => input.backspace(),
                    keysym::XK_Delete => input.delete(),
                    keysym::XK_Left => input.left(),
                    keysym::XK_Right => input.right(),
                    keysym::XK_Home => input.home(),
                    keysym::XK_End => input.end(),
                    keysym::XK_Tab if options.choose_mode => mode = next_mode(mode),
                    _ => input.insert(&lookup.text),
                }
                window.draw_prompt(options, &input, mode)?;
            }
            xlib::ButtonPress => {
                if unsafe { event.button.button } == 1 {
                    input.end();
                    window.focus_with_time(unsafe { event.button.time });
                    window.draw_prompt(options, &input, mode)?;
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn approve(request: &ApprovalRequest) -> Result<bool> {
    let arguments =
        serde_json::to_string_pretty(&request.arguments).unwrap_or_else(|_| "{}".to_string());
    let body = truncate_chars(
        &format!(
            "Tool: {}\nRisk: {:?}\nReason: {}\n\nArguments:\n{}\n\n[Y] allow once    [N / Esc] deny",
            request.decision.tool_name, request.decision.risk, request.decision.reason, arguments
        ),
        APPROVAL_MAX_CHARS,
    );
    let height = approval_height(&body);
    let mut window = NativeWindow::new(APPROVAL_WIDTH, height, "Roamer tool approval")?;
    window.draw_text_bubble(&body, APPROVAL_WIDTH, height, 11)?;
    let deadline = Instant::now() + request.timeout;

    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            window.hide();
            return Ok(false);
        }
        let Some(mut event) = window.next_event(Some(remaining))? else {
            window.hide();
            return Ok(false);
        };
        if unsafe { xlib::XFilterEvent(&mut event, window.win) } != 0 {
            continue;
        }
        match event.get_type() {
            xlib::Expose => window.draw_text_bubble(&body, APPROVAL_WIDTH, height, 11)?,
            xlib::KeyPress => {
                let lookup = window.lookup_key(unsafe { event.key });
                let answer = lookup.text.trim().to_ascii_lowercase();
                if answer == "y" {
                    window.hide();
                    return Ok(true);
                }
                if answer == "n"
                    || matches!(
                        lookup.keysym as u32,
                        keysym::XK_Escape | keysym::XK_Return | keysym::XK_KP_Enter
                    )
                {
                    window.hide();
                    return Ok(false);
                }
            }
            xlib::ButtonPress => {
                window.focus_with_time(unsafe { event.button.time });
            }
            _ => {}
        }
    }
}

#[derive(Default)]
struct InputBuffer {
    chars: Vec<char>,
    cursor: usize,
}

impl InputBuffer {
    fn text(&self) -> String {
        self.chars.iter().collect()
    }

    fn insert(&mut self, value: &str) {
        for character in value.chars().filter(|character| !character.is_control()) {
            if self.chars.len() >= MAX_INPUT_CHARS {
                break;
            }
            self.chars.insert(self.cursor, character);
            self.cursor += 1;
        }
    }

    fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.chars.remove(self.cursor);
        }
    }

    fn delete(&mut self) {
        if self.cursor < self.chars.len() {
            self.chars.remove(self.cursor);
        }
    }

    fn left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    fn right(&mut self) {
        self.cursor = (self.cursor + 1).min(self.chars.len());
    }

    fn home(&mut self) {
        self.cursor = 0;
    }

    fn end(&mut self) {
        self.cursor = self.chars.len();
    }

    fn visible(&self, password: bool, max_chars: usize) -> String {
        let left = self.cursor.saturating_sub(max_chars / 2);
        let right = (left + max_chars).min(self.chars.len());
        let left = right.saturating_sub(max_chars);
        let mut visible = self.chars[left..right]
            .iter()
            .map(|character| if password { '•' } else { *character })
            .collect::<Vec<_>>();
        visible.insert(self.cursor - left, '│');
        visible.into_iter().collect()
    }
}

struct KeyLookup {
    keysym: c_ulong,
    text: String,
}

struct NativeWindow {
    dpy: *mut xlib::Display,
    win: xlib::Window,
    cmap: xlib::Colormap,
    surface: Surface,
    cr: Context,
    im: xlib::XIM,
    ic: xlib::XIC,
}

impl NativeWindow {
    fn new(width: i32, height: i32, title: &str) -> Result<Self> {
        unsafe {
            let dpy = xlib::XOpenDisplay(ptr::null());
            if dpy.is_null() {
                return Err(anyhow!("Cannot open X display"));
            }
            let screen = xlib::XDefaultScreen(dpy);
            let root = xlib::XRootWindow(dpy, screen);
            let (visual, depth) = find_argb_visual(dpy, screen);
            let cmap = xlib::XCreateColormap(dpy, root, visual, xlib::AllocNone);
            let (x, y) = prompt_position(dpy, root, width, height, screen);

            let mut attributes = std::mem::zeroed::<xlib::XSetWindowAttributes>();
            attributes.colormap = cmap;
            attributes.background_pixel = 0;
            attributes.border_pixel = 0;
            attributes.event_mask = xlib::ExposureMask
                | xlib::KeyPressMask
                | xlib::ButtonPressMask
                | xlib::FocusChangeMask
                | xlib::StructureNotifyMask;
            let mask = xlib::CWColormap
                | xlib::CWBackPixel
                | xlib::CWBorderPixel
                | xlib::CWEventMask;
            let win = xlib::XCreateWindow(
                dpy,
                root,
                x,
                y,
                width as u32,
                height as u32,
                0,
                depth,
                xlib::InputOutput as u32,
                visual,
                mask,
                &mut attributes,
            );
            if win == 0 {
                xlib::XFreeColormap(dpy, cmap);
                xlib::XCloseDisplay(dpy);
                return Err(anyhow!("failed to create X11 prompt window"));
            }
            let title = CString::new(title)?;
            xlib::XStoreName(dpy, win, title.as_ptr());

            let res_name = CString::new("roamer")?;
            let res_class = CString::new("Roamer")?;
            let class_hints = xlib::XClassHint {
                res_name: res_name.as_ptr() as *mut i8,
                res_class: res_class.as_ptr() as *mut i8,
            };
            let class_hints_ptr = xlib::XAllocClassHint();
            if !class_hints_ptr.is_null() {
                *class_hints_ptr = class_hints;
                xlib::XSetClassHint(dpy, win, class_hints_ptr);
                xlib::XFree(class_hints_ptr as *mut libc::c_void);
            }

            // --- EWMH hints: dialog, above, skip-taskbar/pager --------
            // Using a managed window (no override_redirect) so that Mutter
            // and other compositors track this window for focus.
            let wm_type = xlib::XInternAtom(
                dpy,
                c"_NET_WM_WINDOW_TYPE".as_ptr(),
                xlib::False,
            );
            let wm_type_dialog = xlib::XInternAtom(
                dpy,
                c"_NET_WM_WINDOW_TYPE_DIALOG".as_ptr(),
                xlib::False,
            );
            xlib::XChangeProperty(
                dpy,
                win,
                wm_type,
                xlib::XA_ATOM,
                32,
                xlib::PropModeReplace,
                &wm_type_dialog as *const _ as *const u8,
                1,
            );

            let wm_state = xlib::XInternAtom(
                dpy,
                c"_NET_WM_STATE".as_ptr(),
                xlib::False,
            );
            let wm_above = xlib::XInternAtom(
                dpy,
                c"_NET_WM_STATE_ABOVE".as_ptr(),
                xlib::False,
            );
            let wm_skip_tb = xlib::XInternAtom(
                dpy,
                c"_NET_WM_STATE_SKIP_TASKBAR".as_ptr(),
                xlib::False,
            );
            let wm_skip_pg = xlib::XInternAtom(
                dpy,
                c"_NET_WM_STATE_SKIP_PAGER".as_ptr(),
                xlib::False,
            );
            let states = [wm_above, wm_skip_tb, wm_skip_pg];
            xlib::XChangeProperty(
                dpy,
                win,
                wm_state,
                xlib::XA_ATOM,
                32,
                xlib::PropModeReplace,
                states.as_ptr() as *const u8,
                states.len() as i32,
            );

            // Motif hints: remove WM decorations (title bar, borders).
            // struct { flags, functions, decorations, input_mode, status }
            let motif_hints = xlib::XInternAtom(
                dpy,
                c"_MOTIF_WM_HINTS".as_ptr(),
                xlib::False,
            );
            let hints: [c_ulong; 5] = [
                2,  // MWM_HINTS_DECORATIONS
                0,
                0,  // no decorations
                0,
                0,
            ];
            xlib::XChangeProperty(
                dpy,
                win,
                motif_hints,
                motif_hints,
                32,
                xlib::PropModeReplace,
                hints.as_ptr() as *const u8,
                5,
            );

            // Mark as transient for the root window so Mutter treats it
            // as a dialog that should receive focus immediately.
            xlib::XSetTransientForHint(dpy, win, root);

            // Fixed size — tell the WM not to resize.
            let mut size_hints = std::mem::zeroed::<xlib::XSizeHints>();
            size_hints.flags = xlib::PMinSize | xlib::PMaxSize | xlib::PPosition;
            size_hints.min_width = width;
            size_hints.min_height = height;
            size_hints.max_width = width;
            size_hints.max_height = height;
            xlib::XSetWMNormalHints(dpy, win, &mut size_hints);

            // ---- Cairo surface ------------------------------------
            let xscreen = xlib::XScreenOfDisplay(dpy, screen);
            let format = xrender::XRenderFindVisualFormat(dpy, visual);
            let raw = cairo_xlib_surface_create_with_xrender_format(
                dpy, win, xscreen, format, width, height,
            );
            let surface = Surface::from_raw_full(raw)
                .map_err(|error| anyhow!("create X11 Cairo surface: {error}"))?;
            let cr = Context::new(&surface)?;

            let _ = libc::setlocale(libc::LC_CTYPE, c"".as_ptr());
            let _ = xlib::XSetLocaleModifiers(c"".as_ptr());
            let im = xlib::XOpenIM(dpy, ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
            let ic = if im.is_null() {
                ptr::null_mut()
            } else {
                xlib::XCreateIC(
                    im,
                    c"inputStyle".as_ptr(),
                    (xlib::XIMPreeditNothing | xlib::XIMStatusNothing) as c_ulong,
                    c"clientWindow".as_ptr(),
                    win,
                    c"focusWindow".as_ptr(),
                    win,
                    ptr::null::<c_char>(),
                )
            };

            xlib::XMapRaised(dpy, win);
            xlib::XFlush(dpy);

            // Wait for MapNotify so the window is confirmed viewable
            // before attempting focus/grab. Without this, Mutter and
            // similar compositors silently reject the grab.
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                if Instant::now() >= deadline {
                    break;
                }
                if xlib::XPending(dpy) > 0 {
                    let mut ev = std::mem::zeroed::<xlib::XEvent>();
                    xlib::XNextEvent(dpy, &mut ev);
                    if ev.get_type() == xlib::MapNotify {
                        break;
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(4));
                }
            }

            let window = Self {
                dpy,
                win,
                cmap,
                surface,
                cr,
                im,
                ic,
            };
            window.grab_keyboard();
            window.focus();
            Ok(window)
        }
    }

    fn draw_prompt(
        &mut self,
        options: &PromptOptions,
        input: &InputBuffer,
        mode: RunMode,
    ) -> Result<()> {
        let prefix = if options.choose_mode {
            format!("[{}] > ", mode.as_str())
        } else {
            "> ".to_string()
        };
        let value = if input.chars.is_empty() {
            format!("{prefix}│  {}", options.placeholder)
        } else {
            format!("{prefix}{}", input.visible(options.password, 48))
        };
        self.draw_text_bubble(&value, PROMPT_WIDTH, PROMPT_HEIGHT, 12)
    }

    fn draw_text_bubble(&mut self, text: &str, width: i32, height: i32, size: i32) -> Result<()> {
        self.cr.save()?;
        self.cr.set_operator(Operator::Source);
        self.cr.set_source_rgba(0.0, 0.0, 0.0, 0.0);
        self.cr.paint()?;
        self.cr.set_operator(Operator::Over);
        rounded_rect(
            &self.cr,
            0.75,
            0.75,
            width as f64 - 1.5,
            height as f64 - 1.5,
            8.0,
        );
        self.cr.set_source_rgba(BG.0, BG.1, BG.2, BG.3);
        self.cr.fill_preserve()?;
        self.cr
            .set_source_rgba(ACCENT.0, ACCENT.1, ACCENT.2, ACCENT.3);
        self.cr.set_line_width(1.5);
        self.cr.stroke()?;

        let layout = create_text_layout(&self.cr, text, width as f64 - 24.0, size);
        self.cr.set_source_rgba(ACCENT.0, ACCENT.1, ACCENT.2, 1.0);
        self.cr
            .move_to(12.0, if height <= PROMPT_HEIGHT { 12.0 } else { 10.0 });
        show_layout(&self.cr, &layout);
        self.cr.restore()?;
        self.surface.flush();
        unsafe {
            xlib::XFlush(self.dpy);
        }
        Ok(())
    }

    fn lookup_key(&self, mut event: xlib::XKeyEvent) -> KeyLookup {
        unsafe {
            let mut buffer = [0i8; 4096];
            let mut keysym = 0;
            let length = if self.ic.is_null() {
                xlib::XLookupString(
                    &mut event,
                    buffer.as_mut_ptr(),
                    buffer.len() as c_int,
                    &mut keysym,
                    ptr::null_mut(),
                )
            } else {
                let mut status = 0;
                xlib::Xutf8LookupString(
                    self.ic,
                    &mut event,
                    buffer.as_mut_ptr(),
                    buffer.len() as c_int,
                    &mut keysym,
                    &mut status,
                )
            };
            let length = (length.max(0) as usize).min(buffer.len());
            let bytes = std::slice::from_raw_parts(buffer.as_ptr() as *const u8, length);
            KeyLookup {
                keysym,
                text: String::from_utf8_lossy(bytes).into_owned(),
            }
        }
    }

    fn next_event(&self, timeout: Option<Duration>) -> Result<Option<xlib::XEvent>> {
        let started = Instant::now();
        loop {
            unsafe {
                if xlib::XPending(self.dpy) > 0 {
                    let mut event = std::mem::zeroed::<xlib::XEvent>();
                    xlib::XNextEvent(self.dpy, &mut event);
                    return Ok(Some(event));
                }
            }
            if timeout.is_some_and(|timeout| started.elapsed() >= timeout) {
                return Ok(None);
            }
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    fn hide(&mut self) {
        unsafe {
            xlib::XUngrabKeyboard(self.dpy, xlib::CurrentTime);
            xlib::XUnmapWindow(self.dpy, self.win);
            xlib::XFlush(self.dpy);
        }
    }

    fn focus(&self) {
        self.focus_with_time(xlib::CurrentTime);
    }

    fn focus_with_time(&self, time: c_ulong) {
        unsafe {
            xlib::XRaiseWindow(self.dpy, self.win);
            xlib::XSetInputFocus(self.dpy, self.win, xlib::RevertToParent, time);
            if !self.ic.is_null() {
                xlib::XSetICFocus(self.ic);
            }
            xlib::XFlush(self.dpy);
        }
    }

    fn grab_keyboard(&self) {
        unsafe {
            // Retry briefly in case the server hasn't fully
            // completed the map transition yet.
            for _ in 0..25 {
                let status = xlib::XGrabKeyboard(
                    self.dpy,
                    self.win,
                    xlib::True,
                    xlib::GrabModeAsync,
                    xlib::GrabModeAsync,
                    xlib::CurrentTime,
                );
                if status == xlib::GrabSuccess {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

impl Drop for NativeWindow {
    fn drop(&mut self) {
        self.surface.finish();
        unsafe {
            xlib::XUngrabKeyboard(self.dpy, xlib::CurrentTime);
            if !self.ic.is_null() {
                xlib::XUnsetICFocus(self.ic);
                xlib::XDestroyIC(self.ic);
            }
            if !self.im.is_null() {
                xlib::XCloseIM(self.im);
            }
            xlib::XDestroyWindow(self.dpy, self.win);
            xlib::XFreeColormap(self.dpy, self.cmap);
            xlib::XCloseDisplay(self.dpy);
        }
    }
}

fn prompt_position(
    dpy: *mut xlib::Display,
    root: xlib::Window,
    width: i32,
    height: i32,
    screen: i32,
) -> (i32, i32) {
    unsafe {
        let mut root_return = 0;
        let mut child_return = 0;
        let mut root_x = xlib::XDisplayWidth(dpy, screen) / 2;
        let mut root_y = xlib::XDisplayHeight(dpy, screen) / 2;
        let mut win_x = 0;
        let mut win_y = 0;
        let mut mask = 0;
        let _ = xlib::XQueryPointer(
            dpy,
            root,
            &mut root_return,
            &mut child_return,
            &mut root_x,
            &mut root_y,
            &mut win_x,
            &mut win_y,
            &mut mask,
        );
        let screen_width = xlib::XDisplayWidth(dpy, screen);
        let screen_height = xlib::XDisplayHeight(dpy, screen);
        let x = (root_x - width / 2).clamp(10, (screen_width - width - 10).max(10));
        let y = (root_y - height - 26).clamp(10, (screen_height - height - 10).max(10));
        (x, y)
    }
}

fn approval_height(text: &str) -> i32 {
    let estimated_lines = text.lines().count()
        + text
            .lines()
            .map(|line| line.chars().count() / 76)
            .sum::<usize>();
    (estimated_lines as i32 * 15 + 24).clamp(150, 420)
}

fn rounded_rect(cr: &Context, x: f64, y: f64, width: f64, height: f64, radius: f64) {
    let radius = radius.min(width / 2.0).min(height / 2.0);
    cr.new_sub_path();
    cr.arc(
        x + width - radius,
        y + radius,
        radius,
        -std::f64::consts::FRAC_PI_2,
        0.0,
    );
    cr.arc(
        x + width - radius,
        y + height - radius,
        radius,
        0.0,
        std::f64::consts::FRAC_PI_2,
    );
    cr.arc(
        x + radius,
        y + height - radius,
        radius,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
    );
    cr.arc(
        x + radius,
        y + radius,
        radius,
        std::f64::consts::PI,
        std::f64::consts::PI * 1.5,
    );
    cr.close_path();
}

fn next_mode(mode: RunMode) -> RunMode {
    match mode {
        RunMode::Assist => RunMode::Chat,
        RunMode::Chat => RunMode::Act,
        RunMode::Act => RunMode::Assist,
    }
}

fn truncate_chars(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        value.to_string()
    } else {
        value
            .chars()
            .take(max.saturating_sub(3))
            .collect::<String>()
            + "..."
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_buffer_edits_on_character_boundaries() {
        let mut input = InputBuffer::default();
        input.insert("a🦀b");
        input.left();
        input.backspace();
        assert_eq!(input.text(), "ab");
        input.home();
        input.delete();
        assert_eq!(input.text(), "b");
    }

    #[test]
    fn password_display_masks_without_destroying_cursor_position() {
        let mut input = InputBuffer::default();
        input.insert("secret");
        input.left();
        assert_eq!(input.visible(true, 20), "•••••│•");
        assert_eq!(input.text(), "secret");
    }

    #[test]
    fn mode_cycle_is_stable() {
        assert_eq!(next_mode(RunMode::Assist), RunMode::Chat);
        assert_eq!(next_mode(RunMode::Chat), RunMode::Act);
        assert_eq!(next_mode(RunMode::Act), RunMode::Assist);
    }
}
