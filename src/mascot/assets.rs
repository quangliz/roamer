use cairo::Context;
use libc::{c_char, c_int, c_void};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::CStr;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::OnceLock;

const MAX_EMOTE_SLUG_LEN: usize = 80;
const CANONICAL_VIEWBOX: RsvgRectangle = RsvgRectangle {
    x: -15.0,
    y: -25.0,
    width: 45.0,
    height: 45.0,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum AnimatedPetAsset {
    Walking,
    Idle,
    Happy,
    Sleeping,
    Thinking,
}

impl AnimatedPetAsset {
    pub fn slug(self) -> &'static str {
        match self {
            Self::Walking => "crab-walking",
            Self::Idle => "idle-living",
            Self::Happy => "happy",
            Self::Sleeping => "sleeping",
            Self::Thinking => "working-thinking",
        }
    }
}

#[repr(C)]
struct RsvgHandle {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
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
    fn rsvg_handle_new_from_data(
        data: *const u8,
        data_len: usize,
        error: *mut *mut GError,
    ) -> *mut RsvgHandle;

    fn rsvg_handle_render_document(
        handle: *mut RsvgHandle,
        cr: *mut cairo_sys::cairo_t,
        viewport: *const RsvgRectangle,
        error: *mut *mut GError,
    ) -> c_int;

    fn rsvg_handle_get_intrinsic_dimensions(
        handle: *mut RsvgHandle,
        out_has_width: *mut c_int,
        out_width: *mut c_void,
        out_has_height: *mut c_int,
        out_height: *mut c_void,
        out_has_viewbox: *mut c_int,
        out_viewbox: *mut RsvgRectangle,
    );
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
    viewbox: RsvgRectangle,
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
    static ANIMATED_SVG_CACHE: RefCell<HashMap<(AnimatedPetAsset, usize), SvgHandle>> = RefCell::new(HashMap::new());
    static GENERATED_FRAME_COUNTS: RefCell<HashMap<String, Option<usize>>> = RefCell::new(HashMap::new());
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

pub fn draw_animated_pet_asset(
    cr: &Context,
    asset: AnimatedPetAsset,
    phase: usize,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    flip: bool,
) -> bool {
    if let Some(frame_count) = generated_frame_count(asset.slug())
        && draw_generated_animated_pet_asset(
            cr,
            asset,
            frame_count,
            phase,
            x,
            y,
            width,
            height,
            flip,
        )
    {
        return true;
    }

    draw_pet_asset(cr, asset.slug(), x, y, width, height, flip)
}

fn draw_generated_animated_pet_asset(
    cr: &Context,
    asset: AnimatedPetAsset,
    frame_count: usize,
    phase: usize,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    flip: bool,
) -> bool {
    ANIMATED_SVG_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let phase = phase % frame_count;
        let key = (asset, phase);
        if !cache.contains_key(&key) {
            let Some(path) = generated_frame_path(asset.slug(), phase, frame_count) else {
                return false;
            };
            let Ok(frame) = std::fs::read(path) else {
                return false;
            };
            let Ok(handle) = load_svg_handle_from_data(&frame) else {
                return false;
            };
            cache.insert(key, handle);
        }
        let Some(handle) = cache.get(&key) else {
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
    let source =
        std::fs::read_to_string(path).map_err(|e| format!("could not read SVG asset: {e}"))?;
    let source = materialize_static_svg(&source);
    load_svg_handle_from_data(source.as_bytes())
}

fn materialize_static_svg(source: &str) -> String {
    let mut out = String::with_capacity(source.len() + 64);
    for line in source.lines() {
        if !is_shadow_rect_line(line) {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !source.ends_with('\n') {
        out.pop();
    }
    out
}

fn is_shadow_rect_line(line: &str) -> bool {
    line.contains("<rect") && line.contains("shadow") && line.contains("fill=\"#000")
}

fn load_svg_handle_from_data(data: &[u8]) -> Result<SvgHandle, String> {
    let mut error = ptr::null_mut();
    let raw = unsafe { rsvg_handle_new_from_data(data.as_ptr(), data.len(), &mut error) };
    if raw.is_null() {
        return Err(take_gerror(error, "could not load SVG asset"));
    }
    let viewbox = intrinsic_viewbox(raw);
    Ok(SvgHandle { raw, viewbox })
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

    let viewport = normalized_render_viewport(handle.viewbox, width, height);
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

fn intrinsic_viewbox(raw: *mut RsvgHandle) -> RsvgRectangle {
    let mut has_viewbox = 0;
    let mut viewbox = CANONICAL_VIEWBOX;
    unsafe {
        rsvg_handle_get_intrinsic_dimensions(
            raw,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut has_viewbox,
            &mut viewbox,
        );
    }
    if has_viewbox != 0 && viewbox.width > 0.0 && viewbox.height > 0.0 {
        viewbox
    } else {
        CANONICAL_VIEWBOX
    }
}

fn normalized_render_viewport(viewbox: RsvgRectangle, width: f64, height: f64) -> RsvgRectangle {
    let scale = (width / CANONICAL_VIEWBOX.width).min(height / CANONICAL_VIEWBOX.height);
    let canonical_w = CANONICAL_VIEWBOX.width * scale;
    let canonical_h = CANONICAL_VIEWBOX.height * scale;
    let canvas_x = (width - canonical_w) / 2.0;
    let canvas_y = (height - canonical_h) / 2.0;

    RsvgRectangle {
        x: canvas_x + (viewbox.x - CANONICAL_VIEWBOX.x) * scale,
        y: canvas_y + (viewbox.y - CANONICAL_VIEWBOX.y) * scale,
        width: viewbox.width * scale,
        height: viewbox.height * scale,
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

fn generated_frame_count(slug: &str) -> Option<usize> {
    GENERATED_FRAME_COUNTS.with(|counts| {
        let mut counts = counts.borrow_mut();
        if !counts.contains_key(slug) {
            let count = generated_manifest_path(slug)
                .and_then(|path| std::fs::read_to_string(path).ok())
                .and_then(|manifest| parse_generated_frame_count(&manifest));
            counts.insert(slug.to_string(), count);
        }
        counts.get(slug).copied().flatten()
    })
}

fn generated_manifest_path(slug: &str) -> Option<PathBuf> {
    pet_asset_dirs()
        .iter()
        .map(|dir| dir.join("generated").join(slug).join("manifest.json"))
        .find(|path| path.is_file())
}

fn generated_frame_path(slug: &str, phase: usize, frame_count: usize) -> Option<PathBuf> {
    let width = (frame_count.saturating_sub(1)).to_string().len();
    let file_name = format!("frame-{phase:0width$}.svg");
    pet_asset_dirs()
        .iter()
        .map(|dir| dir.join("generated").join(slug).join(&file_name))
        .find(|path| path.is_file())
}

fn parse_generated_frame_count(manifest: &str) -> Option<usize> {
    let key = "\"frame_count\"";
    let after_key = manifest.get(manifest.find(key)? + key.len()..)?;
    let after_colon = after_key.get(after_key.find(':')? + 1..)?;
    let digits: String = after_colon
        .trim_start()
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect();
    let count = digits.parse::<usize>().ok()?;
    (count > 0).then_some(count)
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
    use super::{
        AnimatedPetAsset, RsvgRectangle, draw_animated_pet_asset, draw_pet_asset,
        generated_frame_count, materialize_static_svg, normalize_emote_slug,
        normalized_render_viewport, parse_generated_frame_count,
    };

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
    fn rendered_idle_frames_are_visibly_different() {
        let first = render_idle_frame(0);
        let later = render_idle_frame(52);

        assert_ne!(first, later);
    }

    #[test]
    fn rendered_sleeping_frames_are_visibly_different() {
        let first = render_sleeping_frame(0);
        let later = render_sleeping_frame(45);

        assert_ne!(first, later);
    }

    #[test]
    fn rendered_thinking_frames_are_visibly_different() {
        let first = render_thinking_frame(0);
        let later = render_thinking_frame(20);

        assert_ne!(first, later);
    }

    #[test]
    fn rendered_happy_shadow_bar_is_removed() {
        let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 120, 120).unwrap();
        {
            let cr = cairo::Context::new(&surface).unwrap();
            assert!(draw_animated_pet_asset(
                &cr,
                AnimatedPetAsset::Happy,
                0,
                0.0,
                0.0,
                120.0,
                120.0,
                false
            ));
        }

        let stride = surface.stride() as usize;
        let data = surface.data().unwrap();
        let max_shadow_alpha = max_alpha_in_rect(&data, stride, 44, 108, 28, 3);
        assert!(
            max_shadow_alpha == 0,
            "expected removed shadow bar, got alpha {max_shadow_alpha}"
        );
    }

    #[test]
    fn normalizes_noncanonical_viewbox_to_shared_scale() {
        let viewport = normalized_render_viewport(
            RsvgRectangle {
                x: 0.0,
                y: 0.0,
                width: 15.0,
                height: 16.0,
            },
            72.0,
            72.0,
        );
        assert!((viewport.x - 24.0).abs() < 0.001);
        assert!((viewport.y - 40.0).abs() < 0.001);
        assert!((viewport.width - 24.0).abs() < 0.001);
        assert!((viewport.height - 25.6).abs() < 0.001);
    }

    #[test]
    fn reports_known_asset_existence() {
        assert!(super::pet_asset_exists("happy"));
        assert!(super::pet_asset_exists("clawd-working-typing.svg"));
        assert!(!super::pet_asset_exists("../happy"));
        assert!(!super::pet_asset_exists("clear"));
    }

    #[test]
    fn parses_generated_frame_count_manifest() {
        assert_eq!(
            parse_generated_frame_count(r#"{ "frame_count": 320, "fps": 20 }"#),
            Some(320)
        );
        assert_eq!(parse_generated_frame_count(r#"{ "frame_count": 0 }"#), None);
        assert_eq!(parse_generated_frame_count(r#"{ "frames": 320 }"#), None);
    }

    #[test]
    fn finds_compiled_frames_for_builtin_animated_assets() {
        for (asset, count) in [
            (AnimatedPetAsset::Walking, 80),
            (AnimatedPetAsset::Idle, 320),
            (AnimatedPetAsset::Happy, 120),
            (AnimatedPetAsset::Sleeping, 360),
            (AnimatedPetAsset::Thinking, 160),
        ] {
            assert_eq!(generated_frame_count(asset.slug()), Some(count));
        }
    }

    #[test]
    fn removes_shadow_rects_before_native_rendering() {
        let source = r##"<svg>
  <rect id="ground-shadow" class="shadow-anim" x="3" y="15" width="9" height="1" fill="#000000"/>
  <rect id="torso" x="2" y="6" width="11" height="7" fill="#DE886D"/>
</svg>"##;

        let frame = materialize_static_svg(source);
        assert!(!frame.contains("ground-shadow"));
        assert!(frame.contains("torso"));
    }

    fn render_idle_frame(phase: usize) -> Vec<u8> {
        let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 120, 120).unwrap();
        {
            let cr = cairo::Context::new(&surface).unwrap();
            assert!(draw_animated_pet_asset(
                &cr,
                AnimatedPetAsset::Idle,
                phase,
                0.0,
                0.0,
                120.0,
                120.0,
                false
            ));
        }
        surface.data().unwrap().to_vec()
    }

    fn render_sleeping_frame(phase: usize) -> Vec<u8> {
        let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 120, 120).unwrap();
        {
            let cr = cairo::Context::new(&surface).unwrap();
            assert!(draw_animated_pet_asset(
                &cr,
                AnimatedPetAsset::Sleeping,
                phase,
                0.0,
                0.0,
                120.0,
                120.0,
                false
            ));
        }
        surface.data().unwrap().to_vec()
    }

    fn render_thinking_frame(phase: usize) -> Vec<u8> {
        let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 120, 120).unwrap();
        {
            let cr = cairo::Context::new(&surface).unwrap();
            assert!(draw_animated_pet_asset(
                &cr,
                AnimatedPetAsset::Thinking,
                phase,
                0.0,
                0.0,
                120.0,
                120.0,
                false
            ));
        }
        surface.data().unwrap().to_vec()
    }

    fn max_alpha_in_rect(
        data: &[u8],
        stride: usize,
        x0: i32,
        y0: i32,
        width: i32,
        height: i32,
    ) -> u8 {
        let mut max_alpha = 0;
        for y in y0..(y0 + height) {
            for x in x0..(x0 + width) {
                let offset = y as usize * stride + x as usize * 4;
                let Some(bytes) = data.get(offset..offset + 4) else {
                    continue;
                };
                let alpha =
                    (u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) >> 24) as u8;
                max_alpha = max_alpha.max(alpha);
            }
        }
        max_alpha
    }
}
