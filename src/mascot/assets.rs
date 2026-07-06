use cairo::Context;
use libc::{c_char, c_int, c_void};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::OnceLock;

const MAX_EMOTE_SLUG_LEN: usize = 80;

#[repr(C)]
struct RsvgHandle {
    _private: [u8; 0],
}

#[repr(C)]
struct RsvgRectangle {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[repr(C)]
struct GError {
    domain: u32,
    code: i32,
    message: *mut c_char,
}

#[link(name = "rsvg-2")]
unsafe extern "C" {
    fn rsvg_handle_new_from_file(
        filename: *const c_char,
        error: *mut *mut GError,
    ) -> *mut RsvgHandle;

    fn rsvg_handle_render_document(
        handle: *mut RsvgHandle,
        cr: *mut cairo_sys::cairo_t,
        viewport: *const RsvgRectangle,
        error: *mut *mut GError,
    ) -> c_int;
}

#[link(name = "gobject-2.0")]
unsafe extern "C" {
    fn g_object_unref(object: *mut c_void);
}

#[link(name = "glib-2.0")]
unsafe extern "C" {
    fn g_error_free(error: *mut GError);
}

struct SvgHandle {
    raw: *mut RsvgHandle,
}

impl Drop for SvgHandle {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe {
                g_object_unref(self.raw.cast());
            }
        }
    }
}

thread_local! {
    static SVG_CACHE: RefCell<HashMap<PathBuf, SvgHandle>> = RefCell::new(HashMap::new());
}

pub fn normalize_emote_slug(raw: &str) -> Option<String> {
    let mut slug = raw.trim().to_ascii_lowercase();
    if slug.is_empty() {
        return None;
    }
    if let Some(stripped) = slug.strip_prefix("clawd-") {
        slug = stripped.to_string();
    }
    if let Some(stripped) = slug.strip_suffix(".svg") {
        slug = stripped.to_string();
    }
    if slug == "clear" || slug == "none" || slug == "off" {
        return Some("clear".to_string());
    }
    if slug.len() > MAX_EMOTE_SLUG_LEN {
        return None;
    }
    if !slug
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return None;
    }
    if slug.starts_with('-') || slug.ends_with('-') || slug.contains("--") {
        return None;
    }
    Some(slug)
}

pub fn draw_pet_asset(
    cr: &Context,
    slug: &str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    flip: bool,
) -> bool {
    let Some(slug) = normalize_emote_slug(slug) else {
        return false;
    };
    if slug == "clear" {
        return false;
    }
    let Some(path) = pet_asset_path(&slug) else {
        return false;
    };

    SVG_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if !cache.contains_key(&path) {
            let Ok(handle) = load_svg_handle(&path) else {
                return false;
            };
            cache.insert(path.clone(), handle);
        }
        let Some(handle) = cache.get(&path) else {
            return false;
        };
        render_svg_handle(cr, handle, x, y, width, height, flip).is_ok()
    })
}

pub fn pet_asset_exists(slug: &str) -> bool {
    let Some(slug) = normalize_emote_slug(slug) else {
        return false;
    };
    slug != "clear" && pet_asset_path(&slug).is_some()
}

fn load_svg_handle(path: &Path) -> Result<SvgHandle, String> {
    let path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| "asset path contains an interior NUL byte".to_string())?;
    let mut error = ptr::null_mut();
    let raw = unsafe { rsvg_handle_new_from_file(path.as_ptr(), &mut error) };
    if raw.is_null() {
        return Err(take_gerror(error, "could not load SVG asset"));
    }
    Ok(SvgHandle { raw })
}

fn render_svg_handle(
    cr: &Context,
    handle: &SvgHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    flip: bool,
) -> Result<(), String> {
    let _ = cr.save();
    cr.translate(x.round(), y.round());
    if flip {
        cr.translate(width.round(), 0.0);
        cr.scale(-1.0, 1.0);
    }

    let viewport = RsvgRectangle {
        x: 0.0,
        y: 0.0,
        width,
        height,
    };
    let mut error = ptr::null_mut();
    let rendered =
        unsafe { rsvg_handle_render_document(handle.raw, cr.to_raw_none(), &viewport, &mut error) };
    let _ = cr.restore();

    if rendered == 0 {
        Err(take_gerror(error, "could not render SVG asset"))
    } else {
        Ok(())
    }
}

fn take_gerror(error: *mut GError, fallback: &str) -> String {
    if error.is_null() {
        return fallback.to_string();
    }

    let message = unsafe {
        if (*error).message.is_null() {
            fallback.to_string()
        } else {
            CStr::from_ptr((*error).message)
                .to_string_lossy()
                .into_owned()
        }
    };
    unsafe {
        g_error_free(error);
    }
    message
}

fn pet_asset_path(slug: &str) -> Option<PathBuf> {
    let file_name = format!("clawd-{slug}.svg");
    pet_asset_dirs()
        .iter()
        .map(|dir| dir.join(&file_name))
        .find(|path| path.is_file())
}

fn pet_asset_dirs() -> &'static Vec<PathBuf> {
    static DIRS: OnceLock<Vec<PathBuf>> = OnceLock::new();
    DIRS.get_or_init(|| {
        let mut dirs = Vec::new();

        if let Ok(path) = std::env::var("ROAMER_PETS_DIR") {
            push_existing_dir(&mut dirs, PathBuf::from(path));
        }

        if let Ok(cwd) = std::env::current_dir() {
            push_existing_dir(&mut dirs, cwd.join("assets").join("pets"));
        }

        if let Ok(exe_path) = std::env::current_exe()
            && let Some(exe_dir) = exe_path.parent()
        {
            push_existing_dir(&mut dirs, exe_dir.join("assets").join("pets"));
            if let Some(parent) = exe_dir.parent() {
                push_existing_dir(&mut dirs, parent.join("assets").join("pets"));
            }
        }

        push_existing_dir(
            &mut dirs,
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("assets")
                .join("pets"),
        );

        dirs
    })
}

fn push_existing_dir(dirs: &mut Vec<PathBuf>, dir: PathBuf) {
    if dir.is_dir() && !dirs.iter().any(|existing| existing == &dir) {
        dirs.push(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::{draw_pet_asset, normalize_emote_slug};

    #[test]
    fn normalizes_asset_names() {
        assert_eq!(normalize_emote_slug("happy"), Some("happy".to_string()));
        assert_eq!(
            normalize_emote_slug("clawd-working-typing.svg"),
            Some("working-typing".to_string())
        );
        assert_eq!(normalize_emote_slug("CLEAR"), Some("clear".to_string()));
    }

    #[test]
    fn rejects_path_like_or_empty_names() {
        assert_eq!(normalize_emote_slug(""), None);
        assert_eq!(normalize_emote_slug("../happy"), None);
        assert_eq!(normalize_emote_slug("happy.svg/../sad"), None);
        assert_eq!(normalize_emote_slug("-happy"), None);
        assert_eq!(normalize_emote_slug("happy-"), None);
    }

    #[test]
    fn renders_known_asset_to_cairo_surface() {
        let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 72, 72).unwrap();
        let cr = cairo::Context::new(&surface).unwrap();
        assert!(draw_pet_asset(&cr, "happy", 0.0, 0.0, 72.0, 72.0, false));
    }

    #[test]
    fn reports_known_asset_existence() {
        assert!(super::pet_asset_exists("happy"));
        assert!(super::pet_asset_exists("clawd-working-typing.svg"));
        assert!(!super::pet_asset_exists("../happy"));
        assert!(!super::pet_asset_exists("clear"));
    }
}
