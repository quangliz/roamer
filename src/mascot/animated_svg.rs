use crate::state::TARGET_FPS;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

thread_local! {
    static ANIMATED_SVG_CACHE: RefCell<HashMap<PathBuf, Option<AnimatedSvg>>> = RefCell::new(HashMap::new());
}

#[derive(Clone, Debug)]
struct AnimatedSvg {
    root: SvgNode,
    defs: HashMap<String, SvgNode>,
    classes: HashMap<String, ClassRule>,
    keyframes: HashMap<String, Vec<Keyframe>>,
}

#[derive(Clone, Debug)]
struct SvgNode {
    tag: String,
    attrs: Vec<(String, String)>,
    children: Vec<SvgNode>,
    text: String,
    bbox: Option<BBox>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Transform {
    tx: f64,
    ty: f64,
    sx: f64,
    sy: f64,
    rot: f64,
}

#[derive(Clone, Debug, Default)]
struct ClassRule {
    transform_origin: Option<(OriginPart, OriginPart)>,
    base_opacity: Option<f64>,
    animation: Option<Animation>,
    delay_var: Option<String>,
    delay_fallback_frames: i32,
}

#[derive(Clone, Debug)]
struct Animation {
    name: String,
    duration_frames: i32,
    timing: Timing,
    alternate: bool,
}

#[derive(Clone, Copy, Debug)]
enum Timing {
    Linear,
    Ease,
    StepEnd,
}

#[derive(Clone, Copy, Debug)]
enum OriginPart {
    Absolute(f64),
    Percent(f64),
}

#[derive(Clone, Copy, Debug)]
struct Keyframe {
    pct: f64,
    transform: Option<Transform>,
    opacity: Option<f64>,
}

#[derive(Clone, Debug)]
struct RenderState {
    fill: Option<Color>,
    opacity: f64,
    vars: Vec<(String, String)>,
}

#[derive(Clone, Copy, Debug)]
struct Color {
    r: f64,
    g: f64,
    b: f64,
}

#[derive(Clone, Copy, Debug)]
struct BBox {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

pub(crate) fn animated_svg_frame_count(path: &Path) -> Option<usize> {
    ANIMATED_SVG_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if !cache.contains_key(path) {
            let asset = std::fs::read_to_string(path)
                .ok()
                .and_then(|source| AnimatedSvg::parse(&source).ok());
            cache.insert(path.to_path_buf(), asset);
        }

        let asset = cache.get(path)?.as_ref()?;
        Some(asset.frame_count())
    })
}

pub(crate) fn animated_svg_frame_source(path: &Path, phase: usize) -> Option<String> {
    ANIMATED_SVG_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if !cache.contains_key(path) {
            let asset = std::fs::read_to_string(path)
                .ok()
                .and_then(|source| AnimatedSvg::parse(&source).ok());
            cache.insert(path.to_path_buf(), asset);
        }

        let asset = cache.get(path)?.as_ref()?;
        Some(asset.materialize_frame(phase))
    })
}

fn compute_static_bbox(
    node: &mut SvgNode,
    defs: &HashMap<String, SvgNode>,
    resolved_defs: &mut HashMap<String, BBox>,
) -> Option<BBox> {
    if let Some(bbox) = node.bbox {
        return Some(bbox);
    }
    let tag = strip_ns(&node.tag);
    let bbox = match tag {
        "rect" => {
            let x = node.attr("x").and_then(parse_float).unwrap_or(0.0);
            let y = node.attr("y").and_then(parse_float).unwrap_or(0.0);
            let width = node.attr("width").and_then(parse_float).unwrap_or(0.0);
            let height = node.attr("height").and_then(parse_float).unwrap_or(0.0);
            Some(BBox {
                x0: x,
                y0: y,
                x1: x + width,
                y1: y + height,
            })
        }
        "path" => node.attr("d").and_then(path_bbox),
        "use" => {
            let href = use_href(node)?;
            let ref_id = href.trim_start_matches('#');
            let ref_bbox = if let Some(resolved) = resolved_defs.get(ref_id) {
                Some(*resolved)
            } else if let Some(referenced) = defs.get(ref_id) {
                let mut ref_node = referenced.clone();
                let bbox = compute_static_bbox(&mut ref_node, defs, resolved_defs);
                if let Some(b) = bbox {
                    resolved_defs.insert(ref_id.to_string(), b);
                }
                bbox
            } else {
                None
            }?;
            let x = node.attr("x").and_then(parse_float).unwrap_or(0.0);
            let y = node.attr("y").and_then(parse_float).unwrap_or(0.0);
            Some(BBox {
                x0: ref_bbox.x0 + x,
                y0: ref_bbox.y0 + y,
                x1: ref_bbox.x1 + x,
                y1: ref_bbox.y1 + y,
            })
        }
        _ => {
            let mut union_box = None;
            for child in &mut node.children {
                if let Some(child_bbox) = compute_static_bbox(child, defs, resolved_defs) {
                    union_box = Some(match union_box {
                        Some(existing) => union_bbox(existing, child_bbox),
                        None => child_bbox,
                    });
                }
            }
            union_box
        }
    };
    node.bbox = bbox;
    bbox
}

impl AnimatedSvg {
    fn parse(source: &str) -> Result<Self, String> {
        let mut root = parse_xml(source).ok_or_else(|| "could not parse SVG XML".to_string())?;
        let mut defs = HashMap::new();
        collect_defs(&root, &mut defs);

        let mut resolved_defs = HashMap::new();
        let mut resolved_defs_nodes = defs.clone();
        for (id, node) in resolved_defs_nodes.iter_mut() {
            if let Some(bbox) = compute_static_bbox(node, &defs, &mut resolved_defs) {
                resolved_defs.insert(id.clone(), bbox);
            }
        }
        defs = resolved_defs_nodes;
        compute_static_bbox(&mut root, &defs, &mut resolved_defs);

        let mut style = String::new();
        collect_style_text(&root, &mut style);
        let (classes, keyframes) = parse_css(&style, TARGET_FPS as i32);
        if keyframes.is_empty() {
            return Err("SVG has no supported animation keyframes".to_string());
        }

        Ok(Self {
            root,
            defs,
            classes,
            keyframes,
        })
    }

    fn frame_count(&self) -> usize {
        self.classes
            .values()
            .filter_map(|rule| rule.animation.as_ref())
            .map(|animation| {
                animation.duration_frames as usize * if animation.alternate { 2 } else { 1 }
            })
            .fold(1, lcm)
    }

    fn materialize_frame(&self, phase: usize) -> String {
        let mut out = String::new();
        let state = RenderState {
            fill: None,
            opacity: 1.0,
            vars: Vec::new(),
        };
        self.write_node(&mut out, &self.root, phase as i32, &state, false);
        out.push('\n');
        out
    }

    fn write_node(
        &self,
        out: &mut String,
        node: &SvgNode,
        phase: i32,
        state: &RenderState,
        from_use: bool,
    ) {
        let tag = strip_ns(&node.tag);
        if tag == "style" || (!from_use && tag == "defs") || is_shadow_rect(node, state) {
            return;
        }

        let style = parse_declarations(node.attr("style").unwrap_or_default());
        let mut next = state.clone();
        for (name, value) in style.iter().filter(|(name, _)| name.starts_with("--")) {
            upsert_var(&mut next.vars, name, value);
        }
        if let Some(fill) = node.attr("fill") {
            next.fill = parse_color(fill);
        }
        if let Some(opacity) = node.attr("opacity").and_then(parse_float) {
            next.opacity *= opacity;
        }
        if let Some(opacity) = style.get("opacity").and_then(|raw| parse_float(raw)) {
            next.opacity *= opacity;
        }

        let (animated_transform, animated_origin, animated_opacity) =
            self.resolve_animation(node, phase, &next);
        let local_opacity = animated_opacity.or_else(|| {
            style
                .get("opacity")
                .and_then(|raw| parse_float(raw))
                .or_else(|| {
                    element_classes(node)
                        .filter_map(|class_name| self.classes.get(class_name))
                        .find_map(|rule| rule.base_opacity)
                })
        });

        if tag == "use" {
            self.write_use_node(
                out,
                node,
                phase,
                &next,
                animated_transform,
                animated_origin,
                local_opacity,
            );
            return;
        }

        out.push('<');
        out.push_str(&node.tag);
        for (name, value) in materialized_attrs(
            node,
            animated_transform,
            animated_origin,
            local_opacity,
            false,
        ) {
            write_attr(out, &name, &value);
        }

        if node.children.is_empty() {
            out.push_str("/>");
            return;
        }

        out.push('>');
        for child in &node.children {
            self.write_node(out, child, phase, &next, from_use);
        }
        out.push_str("</");
        out.push_str(&node.tag);
        out.push('>');
    }

    fn write_use_node(
        &self,
        out: &mut String,
        node: &SvgNode,
        phase: i32,
        state: &RenderState,
        animated_transform: Option<Transform>,
        animated_origin: Option<(f64, f64)>,
        local_opacity: Option<f64>,
    ) {
        let Some(href) = use_href(node) else {
            return;
        };
        let Some(referenced) = self.defs.get(href.trim_start_matches('#')) else {
            return;
        };

        out.push_str("<g");
        for (name, value) in materialized_attrs(
            node,
            animated_transform,
            animated_origin,
            local_opacity,
            true,
        ) {
            write_attr(out, &name, &value);
        }
        out.push('>');
        for child in &referenced.children {
            self.write_node(out, child, phase, state, true);
        }
        out.push_str("</g>");
    }

    fn resolve_animation(
        &self,
        node: &SvgNode,
        phase: i32,
        state: &RenderState,
    ) -> (Option<Transform>, Option<(f64, f64)>, Option<f64>) {
        let mut transform = Transform {
            sx: 1.0,
            sy: 1.0,
            ..Transform::default()
        };
        let mut origin = None;
        let mut opacity = None;
        let mut animated = false;

        for class_name in element_classes(node) {
            let Some(rule) = self.classes.get(class_name) else {
                continue;
            };
            if rule.base_opacity.is_some() && opacity.is_none() {
                opacity = rule.base_opacity;
            }
            if let Some(animation) = &rule.animation {
                let delay = element_delay_frames(rule, state);
                let pct = animation_pct(phase, animation, delay);
                let Some(frames) = self.keyframes.get(&animation.name) else {
                    continue;
                };
                transform.tx += sample_keyframes(frames, pct, animation.timing, "tx", 0.0);
                transform.ty += sample_keyframes(frames, pct, animation.timing, "ty", 0.0);
                transform.sx *= sample_keyframes(frames, pct, animation.timing, "sx", 1.0);
                transform.sy *= sample_keyframes(frames, pct, animation.timing, "sy", 1.0);
                transform.rot += sample_keyframes(frames, pct, animation.timing, "rot", 0.0);
                opacity = Some(sample_keyframes(
                    frames,
                    pct,
                    animation.timing,
                    "opacity",
                    opacity.unwrap_or(1.0),
                ));
                if origin.is_none() {
                    origin = self.resolve_origin(node, rule);
                }
                animated = true;
            }
        }

        if animated {
            (Some(transform), origin, opacity)
        } else {
            (None, origin, opacity)
        }
    }

    fn resolve_origin(&self, node: &SvgNode, rule: &ClassRule) -> Option<(f64, f64)> {
        let (x_part, y_part) = rule.transform_origin?;
        let bbox = self.bbox_for(node)?;
        Some((
            resolve_origin_part(x_part, bbox.x0, bbox.x1),
            resolve_origin_part(y_part, bbox.y0, bbox.y1),
        ))
    }

    fn bbox_for(&self, node: &SvgNode) -> Option<BBox> {
        node.bbox
    }
}

impl SvgNode {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name || strip_ns(key) == name)
            .map(|(_, value)| value.as_str())
    }
}

fn parse_xml(source: &str) -> Option<SvgNode> {
    let mut stack: Vec<SvgNode> = Vec::new();
    let mut root = None;
    let mut pos = 0;

    while let Some(rel_start) = source[pos..].find('<') {
        let start = pos + rel_start;
        if let Some(parent) = stack.last_mut() {
            parent.text.push_str(&source[pos..start]);
        }

        if source[start..].starts_with("<!--") {
            pos = start + source[start..].find("-->")? + 3;
            continue;
        }
        if source[start..].starts_with("<?") || source[start..].starts_with("<!") {
            pos = start + source[start..].find('>')? + 1;
            continue;
        }
        if source[start..].starts_with("</") {
            let end = start + source[start..].find('>')?;
            let node = stack.pop()?;
            if let Some(parent) = stack.last_mut() {
                parent.children.push(node);
            } else {
                root = Some(node);
            }
            pos = end + 1;
            continue;
        }

        let end = find_tag_end(source, start + 1)?;
        let mut raw = source[start + 1..end].trim().to_string();
        let self_closing = raw.ends_with('/');
        if self_closing {
            raw.pop();
        }
        let (tag, attr_text) = split_tag(&raw);
        let node = SvgNode {
            tag: tag.to_string(),
            attrs: parse_attrs(attr_text),
            children: Vec::new(),
            text: String::new(),
            bbox: None,
        };

        if self_closing {
            if let Some(parent) = stack.last_mut() {
                parent.children.push(node);
            } else {
                root = Some(node);
            }
        } else {
            stack.push(node);
        }
        pos = end + 1;
    }

    if let Some(parent) = stack.last_mut() {
        parent.text.push_str(&source[pos..]);
    }
    while let Some(node) = stack.pop() {
        if let Some(parent) = stack.last_mut() {
            parent.children.push(node);
        } else {
            root = Some(node);
        }
    }

    root
}

fn find_tag_end(source: &str, mut pos: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut quote = None;
    while pos < bytes.len() {
        let byte = bytes[pos];
        if quote == Some(byte) {
            quote = None;
        } else if quote.is_none() && (byte == b'\'' || byte == b'"') {
            quote = Some(byte);
        } else if quote.is_none() && byte == b'>' {
            return Some(pos);
        }
        pos += 1;
    }
    None
}

fn split_tag(raw: &str) -> (&str, &str) {
    let raw = raw.trim();
    let tag_end = raw
        .find(|ch: char| ch.is_ascii_whitespace())
        .unwrap_or(raw.len());
    (&raw[..tag_end], raw[tag_end..].trim())
}

fn parse_attrs(raw: &str) -> Vec<(String, String)> {
    let bytes = raw.as_bytes();
    let mut attrs = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        let name_start = pos;
        while pos < bytes.len()
            && !bytes[pos].is_ascii_whitespace()
            && bytes[pos] != b'='
            && bytes[pos] != b'/'
        {
            pos += 1;
        }
        if pos == name_start {
            pos += 1;
            continue;
        }
        let name = raw[name_start..pos].to_string();
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() || bytes[pos] != b'=' {
            attrs.push((name, String::new()));
            continue;
        }
        pos += 1;
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() {
            attrs.push((name, String::new()));
            break;
        }
        let value = if bytes[pos] == b'\'' || bytes[pos] == b'"' {
            let quote = bytes[pos];
            pos += 1;
            let value_start = pos;
            while pos < bytes.len() && bytes[pos] != quote {
                pos += 1;
            }
            let value = raw[value_start..pos].to_string();
            pos += (pos < bytes.len()) as usize;
            value
        } else {
            let value_start = pos;
            while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
            raw[value_start..pos].to_string()
        };
        attrs.push((name, value));
    }
    attrs
}

fn collect_defs(node: &SvgNode, defs: &mut HashMap<String, SvgNode>) {
    if let Some(id) = node.attr("id") {
        defs.insert(id.to_string(), node.clone());
    }
    for child in &node.children {
        collect_defs(child, defs);
    }
}

fn collect_style_text(node: &SvgNode, out: &mut String) {
    if strip_ns(&node.tag) == "style" {
        out.push_str(&node.text);
        out.push('\n');
    }
    for child in &node.children {
        collect_style_text(child, out);
    }
}

fn parse_css(
    source: &str,
    fps: i32,
) -> (HashMap<String, ClassRule>, HashMap<String, Vec<Keyframe>>) {
    let css = clean_css(source);
    let (keyframes, remaining) = extract_keyframes(&css);
    let mut classes = HashMap::new();
    let bytes = remaining.as_bytes();
    let mut pos = 0;

    while pos < bytes.len() {
        if bytes[pos] != b'.' {
            pos += 1;
            continue;
        }
        pos += 1;
        let name_start = pos;
        while pos < bytes.len()
            && (bytes[pos].is_ascii_alphanumeric() || bytes[pos] == b'-' || bytes[pos] == b'_')
        {
            pos += 1;
        }
        if pos == name_start {
            continue;
        }
        let class_name = &remaining[name_start..pos];
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() || bytes[pos] != b'{' {
            continue;
        }
        let Some(end) = find_matching_brace(&remaining, pos) else {
            break;
        };
        let declarations = parse_declarations(&remaining[pos + 1..end]);
        let rule = classes
            .entry(class_name.to_string())
            .or_insert_with(ClassRule::default);

        if let Some(origin) = declarations.get("transform-origin") {
            let parts = split_args(origin);
            if parts.len() >= 2 {
                rule.transform_origin =
                    Some((parse_origin_part(&parts[0]), parse_origin_part(&parts[1])));
            }
        }
        if let Some(opacity) = declarations.get("opacity").and_then(|raw| parse_float(raw)) {
            rule.base_opacity = Some(opacity);
        }
        if let Some(animation_value) = declarations.get("animation") {
            if let Some(animation_name) = split_args(animation_value)
                .into_iter()
                .find(|token| keyframes.contains_key(*token))
                && let Some(duration) = parse_seconds(animation_value)
            {
                let timing = if animation_value.contains("linear") {
                    Timing::Linear
                } else if animation_value.contains("step-end") {
                    Timing::StepEnd
                } else {
                    Timing::Ease
                };
                rule.animation = Some(Animation {
                    name: animation_name.to_string(),
                    duration_frames: (duration * fps as f64).round().max(1.0) as i32,
                    timing,
                    alternate: animation_value.contains("alternate"),
                });
            }
        }
        if let Some(raw_delay) = declarations.get("animation-delay") {
            let (delay_var, delay_raw) = parse_delay_var(raw_delay);
            rule.delay_var = delay_var;
            if let Some(delay) = delay_raw.and_then(|raw| parse_seconds(&raw)) {
                rule.delay_fallback_frames = (delay * fps as f64).round() as i32;
            }
        }

        pos = end + 1;
    }

    (classes, keyframes)
}

fn clean_css(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut pos = 0;
    while let Some(start_rel) = source[pos..].find("/*") {
        let start = pos + start_rel;
        out.push_str(&source[pos..start]);
        let Some(end_rel) = source[start + 2..].find("*/") else {
            return out;
        };
        pos = start + 2 + end_rel + 2;
    }
    out.push_str(&source[pos..]);
    out
}

fn extract_keyframes(css: &str) -> (HashMap<String, Vec<Keyframe>>, String) {
    let mut keyframes = HashMap::new();
    let mut remaining = String::with_capacity(css.len());
    let mut pos = 0;

    while let Some(start_rel) = css[pos..].find("@keyframes") {
        let start = pos + start_rel;
        remaining.push_str(&css[pos..start]);
        let mut cursor = start + "@keyframes".len();
        while cursor < css.len() && css.as_bytes()[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        let name_start = cursor;
        while cursor < css.len()
            && (css.as_bytes()[cursor].is_ascii_alphanumeric()
                || css.as_bytes()[cursor] == b'-'
                || css.as_bytes()[cursor] == b'_')
        {
            cursor += 1;
        }
        let name = css[name_start..cursor].trim();
        while cursor < css.len() && css.as_bytes()[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= css.len() || css.as_bytes()[cursor] != b'{' {
            pos = cursor;
            continue;
        }
        let Some(end) = find_matching_brace(css, cursor) else {
            break;
        };
        keyframes.insert(name.to_string(), parse_keyframe_body(&css[cursor + 1..end]));
        pos = end + 1;
    }
    remaining.push_str(&css[pos..]);
    (keyframes, remaining)
}

fn parse_keyframe_body(body: &str) -> Vec<Keyframe> {
    let mut frames = Vec::new();
    let mut pos = 0;
    while let Some(open_rel) = body[pos..].find('{') {
        let open = pos + open_rel;
        let Some(close) = find_matching_brace(body, open) else {
            break;
        };
        let selectors = body[pos..open].split(',').map(str::trim);
        let declarations = parse_declarations(&body[open + 1..close]);
        let transform = declarations
            .get("transform")
            .map(|raw| parse_transform(raw));
        let opacity = declarations.get("opacity").and_then(|raw| parse_float(raw));
        for selector in selectors {
            if let Some(pct) = parse_percent(selector) {
                frames.push(Keyframe {
                    pct,
                    transform,
                    opacity,
                });
            }
        }
        pos = close + 1;
    }
    frames.sort_by(|a, b| a.pct.total_cmp(&b.pct));
    frames
}

fn find_matching_brace(source: &str, open: usize) -> Option<usize> {
    let mut depth = 0;
    for (offset, ch) in source[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + offset);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_declarations(block: &str) -> HashMap<String, String> {
    let mut declarations = HashMap::new();
    for item in block.split(';') {
        let Some((name, value)) = item.split_once(':') else {
            continue;
        };
        declarations.insert(name.trim().to_string(), value.trim().to_string());
    }
    declarations
}

fn parse_transform(raw: &str) -> Transform {
    let mut transform = Transform {
        sx: 1.0,
        sy: 1.0,
        ..Transform::default()
    };
    for (name, values) in transform_functions(raw) {
        match name.as_str() {
            "translate" | "translate3d" => {
                transform.tx += values.first().copied().unwrap_or(0.0);
                transform.ty += values.get(1).copied().unwrap_or(0.0);
            }
            "translatex" => transform.tx += values.first().copied().unwrap_or(0.0),
            "translatey" => transform.ty += values.first().copied().unwrap_or(0.0),
            "scale" => {
                let sx = values.first().copied().unwrap_or(1.0);
                let sy = values.get(1).copied().unwrap_or(sx);
                transform.sx *= sx;
                transform.sy *= sy;
            }
            "scalex" => transform.sx *= values.first().copied().unwrap_or(1.0),
            "scaley" => transform.sy *= values.first().copied().unwrap_or(1.0),
            "rotate" => transform.rot += values.first().copied().unwrap_or(0.0),
            _ => {}
        }
    }
    transform
}

fn transform_functions(raw: &str) -> Vec<(String, Vec<f64>)> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(open_rel) = raw[pos..].find('(') {
        let open = pos + open_rel;
        let name = raw[pos..open].trim().to_ascii_lowercase();
        let Some(close_rel) = raw[open + 1..].find(')') else {
            break;
        };
        let close = open + 1 + close_rel;
        let values = split_args(&raw[open + 1..close])
            .iter()
            .filter_map(|value| parse_css_number(value))
            .collect();
        out.push((name, values));
        pos = close + 1;
    }
    out
}

fn sample_keyframes(
    frames: &[Keyframe],
    pct: f64,
    timing: Timing,
    component: &str,
    default: f64,
) -> f64 {
    let values: Vec<(f64, f64)> = frames
        .iter()
        .filter_map(|frame| {
            let value = match component {
                "opacity" => frame.opacity,
                "tx" => frame.transform.map(|transform| transform.tx),
                "ty" => frame.transform.map(|transform| transform.ty),
                "sx" => frame.transform.map(|transform| transform.sx),
                "sy" => frame.transform.map(|transform| transform.sy),
                "rot" => frame.transform.map(|transform| transform.rot),
                _ => None,
            }?;
            Some((frame.pct, value))
        })
        .collect();

    if values.is_empty() {
        return default;
    }
    if pct <= values[0].0 {
        return values[0].1;
    }
    for pair in values.windows(2) {
        let (left_pct, left_value) = pair[0];
        let (right_pct, right_value) = pair[1];
        if pct <= right_pct {
            if matches!(timing, Timing::StepEnd) {
                return if pct >= right_pct {
                    right_value
                } else {
                    left_value
                };
            }
            let span = (right_pct - left_pct).max(0.000001);
            let mut t = (pct - left_pct) / span;
            if matches!(timing, Timing::Ease) {
                t = t * t * (3.0 - 2.0 * t);
            }
            return left_value + (right_value - left_value) * t;
        }
    }
    values.last().map(|(_, value)| *value).unwrap_or(default)
}

fn animation_pct(phase: i32, animation: &Animation, delay_frames: i32) -> f64 {
    let visual_frames = animation.duration_frames * if animation.alternate { 2 } else { 1 };
    let mut local = (phase - delay_frames).rem_euclid(visual_frames);
    if animation.alternate && local >= animation.duration_frames {
        local = visual_frames - local;
    }
    local as f64 * 100.0 / animation.duration_frames as f64
}

fn element_delay_frames(rule: &ClassRule, state: &RenderState) -> i32 {
    let Some(var) = &rule.delay_var else {
        return rule.delay_fallback_frames;
    };
    let name = format!("--{var}");
    state
        .vars
        .iter()
        .rev()
        .find(|(key, _)| key == &name)
        .and_then(|(_, value)| parse_seconds(value))
        .map(|seconds| (seconds * TARGET_FPS as f64).round() as i32)
        .unwrap_or(rule.delay_fallback_frames)
}

fn parse_delay_var(raw: &str) -> (Option<String>, Option<String>) {
    let Some(var_start) = raw.find("var(") else {
        return (None, Some(raw.to_string()));
    };
    let body = &raw[var_start + 4..];
    let Some(body_end) = body.find(')') else {
        return (None, Some(raw.to_string()));
    };
    let body = &body[..body_end];
    let Some(var_name_start) = body.find("--") else {
        return (None, Some(raw.to_string()));
    };
    let after_var = &body[var_name_start + 2..];
    let Some((name, fallback)) = after_var.split_once(',') else {
        return (Some(after_var.trim().to_string()), None);
    };
    (
        Some(name.trim().to_string()),
        Some(fallback.trim().to_string()),
    )
}

fn materialized_attrs(
    node: &SvgNode,
    animated_transform: Option<Transform>,
    animated_origin: Option<(f64, f64)>,
    local_opacity: Option<f64>,
    expanding_use: bool,
) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let mut transform = node.attr("transform").map(str::to_string);
    let mut opacity = node.attr("opacity").and_then(parse_float);

    if expanding_use {
        let x = node.attr("x").and_then(parse_float).unwrap_or(0.0);
        let y = node.attr("y").and_then(parse_float).unwrap_or(0.0);
        if x != 0.0 || y != 0.0 {
            append_transform(
                &mut transform,
                &format!("translate({},{})", fmt_num(x), fmt_num(y)),
            );
        }
    }
    if let Some(animated_transform) = animated_transform {
        let transform_text = transform_to_svg(animated_transform, animated_origin);
        if !transform_text.is_empty() {
            append_transform(&mut transform, &transform_text);
        }
    }
    if let Some(local_opacity) = local_opacity {
        opacity = Some(opacity.unwrap_or(1.0) * local_opacity);
    }

    for (name, value) in &node.attrs {
        let plain_name = strip_ns(name);
        if matches!(plain_name, "class" | "style" | "transform" | "opacity") {
            continue;
        }
        if expanding_use && matches!(plain_name, "href" | "x" | "y") {
            continue;
        }
        attrs.push((name.clone(), value.clone()));
    }
    if let Some(transform) = transform {
        attrs.push(("transform".to_string(), transform));
    }
    if let Some(opacity) = opacity {
        attrs.push(("opacity".to_string(), fmt_num(opacity.clamp(0.0, 1.0))));
    }
    attrs
}

fn append_transform(target: &mut Option<String>, addition: &str) {
    if addition.is_empty() {
        return;
    }
    match target {
        Some(existing) if !existing.is_empty() => {
            existing.push(' ');
            existing.push_str(addition);
        }
        _ => *target = Some(addition.to_string()),
    }
}

fn transform_to_svg(transform: Transform, origin: Option<(f64, f64)>) -> String {
    let mut parts = Vec::new();
    if transform.tx != 0.0 || transform.ty != 0.0 {
        parts.push(format!(
            "translate({},{})",
            fmt_num(transform.tx),
            fmt_num(transform.ty)
        ));
    }
    if transform.rot != 0.0 {
        if let Some((ox, oy)) = origin {
            parts.push(format!(
                "rotate({},{},{})",
                fmt_num(transform.rot),
                fmt_num(ox),
                fmt_num(oy)
            ));
        } else {
            parts.push(format!("rotate({})", fmt_num(transform.rot)));
        }
    }
    if transform.sx != 1.0 || transform.sy != 1.0 {
        if let Some((ox, oy)) = origin {
            parts.push(format!("translate({},{})", fmt_num(ox), fmt_num(oy)));
            parts.push(format!(
                "scale({},{})",
                fmt_num(transform.sx),
                fmt_num(transform.sy)
            ));
            parts.push(format!("translate({},{})", fmt_num(-ox), fmt_num(-oy)));
        } else {
            parts.push(format!(
                "scale({},{})",
                fmt_num(transform.sx),
                fmt_num(transform.sy)
            ));
        }
    }
    parts.join(" ")
}

fn write_attr(out: &mut String, name: &str, value: &str) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out.push('"');
}

fn fmt_num(value: f64) -> String {
    let value = if value.abs() < 0.000001 { 0.0 } else { value };
    let mut text = format!("{value:.4}");
    while text.contains('.') && text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    if text.is_empty() {
        "0".to_string()
    } else {
        text
    }
}

fn path_bbox(raw: &str) -> Option<BBox> {
    let tokens = path_tokens(raw);
    let mut command = 'M';
    let mut pos = 0;
    let mut x = 0.0;
    let mut y = 0.0;
    let mut sx = 0.0;
    let mut sy = 0.0;
    let mut bbox = None;

    while pos < tokens.len() {
        if let PathToken::Command(ch) = tokens[pos] {
            command = ch;
            pos += 1;
        }
        match command {
            'M' | 'm' => {
                let (nx, ny) = read_pair(&tokens, &mut pos)?;
                if command == 'm' {
                    x += nx;
                    y += ny;
                } else {
                    x = nx;
                    y = ny;
                }
                sx = x;
                sy = y;
                bbox = Some(add_point_bbox(bbox, x, y));
                command = if command == 'm' { 'l' } else { 'L' };
            }
            'L' | 'l' => {
                let (nx, ny) = read_pair(&tokens, &mut pos)?;
                if command == 'l' {
                    x += nx;
                    y += ny;
                } else {
                    x = nx;
                    y = ny;
                }
                bbox = Some(add_point_bbox(bbox, x, y));
            }
            'H' | 'h' => {
                let nx = read_number(&tokens, &mut pos)?;
                if command == 'h' {
                    x += nx;
                } else {
                    x = nx;
                }
                bbox = Some(add_point_bbox(bbox, x, y));
            }
            'V' | 'v' => {
                let ny = read_number(&tokens, &mut pos)?;
                if command == 'v' {
                    y += ny;
                } else {
                    y = ny;
                }
                bbox = Some(add_point_bbox(bbox, x, y));
            }
            'Z' | 'z' => {
                x = sx;
                y = sy;
                bbox = Some(add_point_bbox(bbox, x, y));
            }
            _ => return bbox,
        }
    }
    bbox
}

#[derive(Clone, Copy, Debug)]
enum PathToken {
    Command(char),
    Number(f64),
}

fn path_tokens(raw: &str) -> Vec<PathToken> {
    let mut tokens = Vec::new();
    let bytes = raw.as_bytes();
    let mut pos = 0;
    while pos < bytes.len() {
        let ch = raw[pos..].chars().next().unwrap_or('\0');
        if ch.is_ascii_whitespace() || ch == ',' {
            pos += ch.len_utf8();
        } else if ch.is_ascii_alphabetic() {
            tokens.push(PathToken::Command(ch));
            pos += ch.len_utf8();
        } else {
            let start = pos;
            pos += ch.len_utf8();
            while pos < bytes.len() {
                let ch = raw[pos..].chars().next().unwrap_or('\0');
                if ch.is_ascii_digit() || matches!(ch, '.' | '-' | '+' | 'e' | 'E') {
                    pos += ch.len_utf8();
                } else {
                    break;
                }
            }
            if let Ok(value) = raw[start..pos].parse::<f64>() {
                tokens.push(PathToken::Number(value));
            }
        }
    }
    tokens
}

fn read_number(tokens: &[PathToken], pos: &mut usize) -> Option<f64> {
    let Some(PathToken::Number(value)) = tokens.get(*pos).copied() else {
        return None;
    };
    *pos += 1;
    Some(value)
}

fn read_pair(tokens: &[PathToken], pos: &mut usize) -> Option<(f64, f64)> {
    Some((read_number(tokens, pos)?, read_number(tokens, pos)?))
}

fn parse_color(raw: &str) -> Option<Color> {
    let raw = raw.trim();
    if raw.eq_ignore_ascii_case("none") {
        return None;
    }
    if raw.eq_ignore_ascii_case("black") {
        return Some(Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
        });
    }
    if raw.eq_ignore_ascii_case("white") {
        return Some(Color {
            r: 1.0,
            g: 1.0,
            b: 1.0,
        });
    }
    let hex = raw.strip_prefix('#')?;
    let parse_pair = |value: &str| u8::from_str_radix(value, 16).ok().map(|v| v as f64 / 255.0);
    match hex.len() {
        3 => Some(Color {
            r: parse_pair(&hex[0..1].repeat(2))?,
            g: parse_pair(&hex[1..2].repeat(2))?,
            b: parse_pair(&hex[2..3].repeat(2))?,
        }),
        6 => Some(Color {
            r: parse_pair(&hex[0..2])?,
            g: parse_pair(&hex[2..4])?,
            b: parse_pair(&hex[4..6])?,
        }),
        _ => None,
    }
}

fn is_shadow_rect(node: &SvgNode, state: &RenderState) -> bool {
    if strip_ns(&node.tag) != "rect" {
        return false;
    }
    let identity = format!(
        "{} {}",
        node.attr("id").unwrap_or_default(),
        node.attr("class").unwrap_or_default()
    )
    .to_ascii_lowercase();
    if !identity.contains("shadow") {
        return false;
    }
    let fill = node
        .attr("fill")
        .and_then(parse_color)
        .or(state.fill)
        .unwrap_or(Color {
            r: 1.0,
            g: 1.0,
            b: 1.0,
        });
    fill.r < 0.01 && fill.g < 0.01 && fill.b < 0.01
}

fn use_href(node: &SvgNode) -> Option<&str> {
    node.attr("href").or_else(|| node.attr("xlink:href"))
}

fn element_classes(node: &SvgNode) -> impl Iterator<Item = &str> {
    node.attr("class")
        .unwrap_or_default()
        .split_whitespace()
        .filter(|class_name| !class_name.is_empty())
}

fn upsert_var(vars: &mut Vec<(String, String)>, name: &str, value: &str) {
    if let Some((_, existing)) = vars.iter_mut().find(|(key, _)| key == name) {
        *existing = value.to_string();
    } else {
        vars.push((name.to_string(), value.to_string()));
    }
}

fn parse_origin_part(raw: &str) -> OriginPart {
    let raw = raw.trim();
    if let Some(percent) = raw.strip_suffix('%').and_then(parse_float) {
        OriginPart::Percent(percent / 100.0)
    } else {
        OriginPart::Absolute(parse_css_number(raw).unwrap_or(0.0))
    }
}

fn resolve_origin_part(part: OriginPart, axis_min: f64, axis_max: f64) -> f64 {
    match part {
        OriginPart::Absolute(value) => value,
        OriginPart::Percent(percent) => axis_min + (axis_max - axis_min) * percent,
    }
}

fn parse_percent(raw: &str) -> Option<f64> {
    let raw = raw.trim();
    if raw == "from" {
        Some(0.0)
    } else if raw == "to" {
        Some(100.0)
    } else {
        raw.strip_suffix('%').and_then(parse_float)
    }
}

fn parse_float(raw: &str) -> Option<f64> {
    raw.trim().parse().ok()
}

fn parse_css_number(raw: &str) -> Option<f64> {
    raw.trim()
        .trim_end_matches("px")
        .trim_end_matches("deg")
        .parse()
        .ok()
}

fn parse_seconds(raw: &str) -> Option<f64> {
    for token in split_args(raw) {
        if let Some(value) = token.strip_suffix("ms").and_then(parse_float) {
            return Some(value / 1000.0);
        }
        if let Some(value) = token.strip_suffix('s').and_then(parse_float) {
            return Some(value);
        }
    }
    None
}

fn split_args(raw: &str) -> Vec<&str> {
    raw.split(|ch: char| ch.is_ascii_whitespace() || ch == ',')
        .filter(|part| !part.is_empty())
        .collect()
}

fn strip_ns(raw: &str) -> &str {
    raw.rsplit(['}', ':']).next().unwrap_or(raw)
}

fn union_bbox(left: BBox, right: BBox) -> BBox {
    BBox {
        x0: left.x0.min(right.x0),
        y0: left.y0.min(right.y0),
        x1: left.x1.max(right.x1),
        y1: left.y1.max(right.y1),
    }
}

fn gcd(mut left: usize, mut right: usize) -> usize {
    while right != 0 {
        let next = left % right;
        left = right;
        right = next;
    }
    left.max(1)
}

fn lcm(left: usize, right: usize) -> usize {
    left / gcd(left, right) * right.max(1)
}

fn add_point_bbox(existing: Option<BBox>, x: f64, y: f64) -> BBox {
    match existing {
        Some(bbox) => union_bbox(
            bbox,
            BBox {
                x0: x,
                y0: y,
                x1: x,
                y1: y,
            },
        ),
        None => BBox {
            x0: x,
            y0: y,
            x1: x,
            y1: y,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{AnimatedSvg, path_bbox};

    #[test]
    fn parses_simple_path_bbox() {
        let bbox = path_bbox("M -0.5,-1.5 h1 v1 h-1 z").unwrap();
        assert!((bbox.x0 + 0.5).abs() < 0.001);
        assert!((bbox.y0 + 1.5).abs() < 0.001);
        assert!((bbox.x1 - 0.5).abs() < 0.001);
        assert!((bbox.y1 + 0.5).abs() < 0.001);
    }

    #[test]
    fn parses_current_sleeping_svg_subset() {
        let source = std::fs::read_to_string("assets/pets/clawd-sleeping.svg").unwrap();
        let svg = AnimatedSvg::parse(&source).unwrap();
        assert!(svg.keyframes.contains_key("float-1"));
        assert!(svg.defs.contains_key("pixel-z"));
    }

    #[test]
    fn test_materialize_frames_differ() {
        let source = std::fs::read_to_string("assets/pets/clawd-sleeping.svg").unwrap();
        let svg = AnimatedSvg::parse(&source).unwrap();
        let frame0 = svg.materialize_frame(0);
        let frame10 = svg.materialize_frame(10);
        assert_ne!(frame0, frame10);
    }

    #[test]
    fn test_parse_all_animated_assets() {
        let assets = [
            "assets/pets/clawd-crab-walking.svg",
            "assets/pets/clawd-idle-living.svg",
            "assets/pets/clawd-happy.svg",
            "assets/pets/clawd-sleeping.svg",
            "assets/pets/clawd-working-thinking.svg",
        ];
        for path in assets {
            let source = std::fs::read_to_string(path).unwrap();
            let svg = match AnimatedSvg::parse(&source) {
                Ok(svg) => svg,
                Err(err) => panic!("Failed to parse {}: {}", path, err),
            };

            // Materialize a few frames and try to load them via load_svg_handle_from_data
            let frame0 = svg.materialize_frame(0);
            let frame5 = svg.materialize_frame(5);
            assert_ne!(
                frame0, frame5,
                "Materialized frames 0 and 5 should be distinct for {}",
                path
            );

            for phase in 0..5 {
                let frame_source = svg.materialize_frame(phase);
                assert!(
                    crate::mascot::assets::load_svg_handle_from_data(frame_source.as_bytes())
                        .is_ok(),
                    "Failed to load materialized frame for {} at phase {}",
                    path,
                    phase
                );
            }
        }
    }
}
