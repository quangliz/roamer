#!/usr/bin/env python3
"""Compile a small animated-SVG subset into static SVG frame files.

This is intentionally not a browser. It supports the subset used by Roamer's
pixel-art pet assets: class-based CSS animations, percentage keyframes,
translate/scale/rotate transforms, opacity, delays, alternate direction, and
linear/ease-in-out/step-end timing.
"""

from __future__ import annotations

import argparse
import copy
import json
import math
import re
import sys
import xml.etree.ElementTree as ET
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable


SVG_NS = "http://www.w3.org/2000/svg"
ET.register_namespace("", SVG_NS)


@dataclass(frozen=True)
class Transform:
    tx: float = 0.0
    ty: float = 0.0
    sx: float = 1.0
    sy: float = 1.0
    rot: float = 0.0


@dataclass(frozen=True)
class Keyframe:
    pct: float
    transform: Transform | None = None
    opacity: float | None = None


@dataclass(frozen=True)
class Animation:
    name: str
    duration_frames: int
    delay_frames: int
    timing: str
    alternate: bool

    @property
    def visual_frames(self) -> int:
        return self.duration_frames * (2 if self.alternate else 1)


@dataclass
class ClassRule:
    transform_origin: tuple[str, str] | None = None
    base_opacity: float | None = None
    animation: Animation | None = None
    delay_var: str | None = None
    delay_fallback_frames: int = 0


def clean_css(css: str) -> str:
    return re.sub(r"/\*.*?\*/", "", css, flags=re.S)


def parse_declarations(block: str) -> dict[str, str]:
    declarations: dict[str, str] = {}
    for item in block.split(";"):
        if ":" not in item:
            continue
        name, value = item.split(":", 1)
        declarations[name.strip()] = value.strip()
    return declarations


def extract_keyframes(css: str) -> tuple[dict[str, list[Keyframe]], str]:
    keyframes: dict[str, list[Keyframe]] = {}
    pieces: list[str] = []
    index = 0
    marker = "@keyframes"

    while True:
        start = css.find(marker, index)
        if start < 0:
            pieces.append(css[index:])
            break

        pieces.append(css[index:start])
        name_match = re.match(r"@keyframes\s+([-\w]+)\s*\{", css[start:])
        if not name_match:
            index = start + len(marker)
            continue

        name = name_match.group(1)
        body_start = start + name_match.end()
        depth = 1
        pos = body_start
        while pos < len(css) and depth > 0:
            if css[pos] == "{":
                depth += 1
            elif css[pos] == "}":
                depth -= 1
            pos += 1
        body = css[body_start : pos - 1]
        keyframes[name] = parse_keyframe_body(body)
        index = pos

    return keyframes, "".join(pieces)


def parse_keyframe_body(body: str) -> list[Keyframe]:
    frames: list[Keyframe] = []
    for match in re.finditer(r"([^{}]+)\{([^{}]*)\}", body, flags=re.S):
        selectors = [selector.strip() for selector in match.group(1).split(",")]
        declarations = parse_declarations(match.group(2))
        transform = (
            parse_transform(declarations["transform"])
            if "transform" in declarations
            else None
        )
        opacity = parse_float(declarations.get("opacity"))
        for selector in selectors:
            pct = parse_percent(selector)
            if pct is not None:
                frames.append(Keyframe(pct, transform, opacity))

    return sorted(frames, key=lambda frame: frame.pct)


def parse_percent(selector: str) -> float | None:
    if selector == "from":
        return 0.0
    if selector == "to":
        return 100.0
    if selector.endswith("%"):
        return parse_float(selector[:-1])
    return None


def parse_float(raw: str | None) -> float | None:
    if raw is None:
        return None
    try:
        return float(raw.strip())
    except ValueError:
        return None


def parse_transform(raw: str) -> Transform:
    transform = Transform()
    for name, args in re.findall(r"([A-Za-z]+)\(([^)]*)\)", raw):
        values = [parse_css_number(part) for part in split_args(args)]
        name = name.lower()
        if name in {"translate", "translate3d"}:
            transform = Transform(
                transform.tx + (values[0] if values else 0.0),
                transform.ty + (values[1] if len(values) > 1 else 0.0),
                transform.sx,
                transform.sy,
                transform.rot,
            )
        elif name == "translatex":
            transform = Transform(transform.tx + values[0], transform.ty, transform.sx, transform.sy, transform.rot)
        elif name == "translatey":
            transform = Transform(transform.tx, transform.ty + values[0], transform.sx, transform.sy, transform.rot)
        elif name == "scale":
            sx = values[0] if values else 1.0
            sy = values[1] if len(values) > 1 else sx
            transform = Transform(transform.tx, transform.ty, transform.sx * sx, transform.sy * sy, transform.rot)
        elif name == "scalex":
            transform = Transform(transform.tx, transform.ty, transform.sx * values[0], transform.sy, transform.rot)
        elif name == "scaley":
            transform = Transform(transform.tx, transform.ty, transform.sx, transform.sy * values[0], transform.rot)
        elif name == "rotate":
            transform = Transform(transform.tx, transform.ty, transform.sx, transform.sy, transform.rot + values[0])
    return transform


def split_args(raw: str) -> list[str]:
    return [part for part in re.split(r"[\s,]+", raw.strip()) if part]


def parse_css_number(raw: str) -> float:
    raw = raw.strip()
    raw = raw.removesuffix("px").removesuffix("deg")
    return float(raw)


def parse_seconds(raw: str | None) -> float | None:
    if not raw:
        return None
    match = re.search(r"(-?\d+(?:\.\d+)?)(ms|s)\b", raw)
    if not match:
        return None
    value = float(match.group(1))
    return value / 1000.0 if match.group(2) == "ms" else value


def parse_delay_var(raw: str | None) -> tuple[str | None, str | None]:
    if not raw:
        return None, None
    match = re.search(r"var\(\s*--([-\w]+)\s*,\s*([^)]+)\)", raw)
    if match:
        return match.group(1), match.group(2).strip()
    return None, raw


def parse_css(svg_text: str, fps: int) -> tuple[dict[str, ClassRule], dict[str, list[Keyframe]]]:
    style_text = "\n".join(re.findall(r"<style[^>]*>(.*?)</style>", svg_text, flags=re.S))
    css = clean_css(style_text)
    keyframes, remaining = extract_keyframes(css)

    classes: dict[str, ClassRule] = {}
    for match in re.finditer(r"\.([-\w]+)\s*\{([^{}]*)\}", remaining, flags=re.S):
        class_name = match.group(1)
        declarations = parse_declarations(match.group(2))
        rule = classes.setdefault(class_name, ClassRule())

        if "transform-origin" in declarations:
            parts = split_args(declarations["transform-origin"])
            if len(parts) >= 2:
                rule.transform_origin = (parts[0], parts[1])

        if "opacity" in declarations:
            rule.base_opacity = parse_float(declarations["opacity"])

        animation_value = declarations.get("animation")
        if animation_value:
            animation_name = next(
                (token for token in split_args(animation_value) if token in keyframes),
                None,
            )
            duration = parse_seconds(animation_value)
            if animation_name and duration:
                timing = "ease"
                if "linear" in animation_value:
                    timing = "linear"
                elif "step-end" in animation_value:
                    timing = "step-end"
                alternate = "alternate" in animation_value
                duration_frames = max(1, round(duration * fps))
                rule.animation = Animation(animation_name, duration_frames, 0, timing, alternate)

        delay_var, delay_raw = parse_delay_var(declarations.get("animation-delay"))
        rule.delay_var = delay_var
        delay_seconds = parse_seconds(delay_raw)
        if delay_seconds is not None:
            rule.delay_fallback_frames = round(delay_seconds * fps)

    return classes, keyframes


def frame_count_for(classes: dict[str, ClassRule]) -> int:
    count = 1
    for rule in classes.values():
        if rule.animation:
            count = math.lcm(count, rule.animation.visual_frames)
    return count


def iter_elements(root: ET.Element) -> Iterable[ET.Element]:
    yield root
    for child in root:
        yield from iter_elements(child)


def strip_ns(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]


def element_classes(element: ET.Element) -> list[str]:
    return [name for name in element.get("class", "").split() if name]


def style_declarations(element: ET.Element) -> dict[str, str]:
    return parse_declarations(element.get("style", ""))


def element_delay_frames(element: ET.Element, rule: ClassRule, fps: int) -> int:
    if not rule.delay_var:
        return rule.delay_fallback_frames
    raw = style_declarations(element).get(f"--{rule.delay_var}")
    seconds = parse_seconds(raw)
    if seconds is None:
        return rule.delay_fallback_frames
    return round(seconds * fps)


def sample_keyframes(
    frames: list[Keyframe],
    pct: float,
    timing: str,
    component: str,
    default: float,
) -> float:
    values: list[tuple[float, float]] = []
    for frame in frames:
        value: float | None = None
        if component == "opacity":
            value = frame.opacity
        elif frame.transform is not None:
            value = getattr(frame.transform, component)
        if value is not None:
            values.append((frame.pct, value))

    if not values:
        return default
    if pct <= values[0][0]:
        return values[0][1]

    for (left_pct, left_value), (right_pct, right_value) in zip(values, values[1:]):
        if pct <= right_pct:
            if timing == "step-end":
                return right_value if pct >= right_pct else left_value
            span = max(0.000001, right_pct - left_pct)
            t = (pct - left_pct) / span
            if timing == "ease":
                t = t * t * (3.0 - 2.0 * t)
            return left_value + (right_value - left_value) * t

    return values[-1][1]


def animation_pct(phase: int, animation: Animation, delay_frames: int) -> float:
    visual_frames = animation.visual_frames
    local = (phase - delay_frames) % visual_frames
    if animation.alternate and local >= animation.duration_frames:
        local = visual_frames - local
    return local * 100.0 / animation.duration_frames


def bbox_for(element: ET.Element, defs: dict[str, ET.Element]) -> tuple[float, float, float, float] | None:
    tag = strip_ns(element.tag)
    if tag == "rect":
        x = parse_float(element.get("x")) or 0.0
        y = parse_float(element.get("y")) or 0.0
        width = parse_float(element.get("width")) or 0.0
        height = parse_float(element.get("height")) or 0.0
        return (x, y, x + width, y + height)

    if tag == "use":
        href = element.get("href") or element.get("{http://www.w3.org/1999/xlink}href")
        if href and href.startswith("#") and href[1:] in defs:
            child_box = bbox_for(defs[href[1:]], defs)
            if child_box:
                x = parse_float(element.get("x")) or 0.0
                y = parse_float(element.get("y")) or 0.0
                return (
                    child_box[0] + x,
                    child_box[1] + y,
                    child_box[2] + x,
                    child_box[3] + y,
                )

    boxes = [bbox for child in element if (bbox := bbox_for(child, defs)) is not None]
    if not boxes:
        return None
    return (
        min(box[0] for box in boxes),
        min(box[1] for box in boxes),
        max(box[2] for box in boxes),
        max(box[3] for box in boxes),
    )


def parse_origin_part(raw: str, axis_min: float, axis_max: float) -> float:
    raw = raw.strip()
    if raw.endswith("%"):
        return axis_min + (axis_max - axis_min) * (float(raw[:-1]) / 100.0)
    return parse_css_number(raw)


def resolve_origin(
    element: ET.Element,
    rule: ClassRule,
    defs: dict[str, ET.Element],
) -> tuple[float, float] | None:
    if not rule.transform_origin:
        return None
    x_raw, y_raw = rule.transform_origin
    bbox = bbox_for(element, defs) or (0.0, 0.0, 0.0, 0.0)
    return (
        parse_origin_part(x_raw, bbox[0], bbox[2]),
        parse_origin_part(y_raw, bbox[1], bbox[3]),
    )


def fmt_num(value: float) -> str:
    if abs(value) < 0.000001:
        value = 0.0
    text = f"{value:.4f}".rstrip("0").rstrip(".")
    return text if text else "0"


def transform_to_svg(transform: Transform, origin: tuple[float, float] | None) -> str:
    parts: list[str] = []
    if transform.tx or transform.ty:
        parts.append(f"translate({fmt_num(transform.tx)},{fmt_num(transform.ty)})")
    if transform.rot:
        if origin:
            parts.append(f"rotate({fmt_num(transform.rot)},{fmt_num(origin[0])},{fmt_num(origin[1])})")
        else:
            parts.append(f"rotate({fmt_num(transform.rot)})")
    if transform.sx != 1.0 or transform.sy != 1.0:
        if origin:
            parts.append(f"translate({fmt_num(origin[0])},{fmt_num(origin[1])})")
            parts.append(f"scale({fmt_num(transform.sx)},{fmt_num(transform.sy)})")
            parts.append(f"translate({fmt_num(-origin[0])},{fmt_num(-origin[1])})")
        else:
            parts.append(f"scale({fmt_num(transform.sx)},{fmt_num(transform.sy)})")
    return " ".join(parts)


def collect_defs(root: ET.Element) -> dict[str, ET.Element]:
    return {
        element_id: element
        for element in iter_elements(root)
        if (element_id := element.get("id"))
    }


def remove_styles_and_shadows(parent: ET.Element) -> None:
    for child in list(parent):
        tag = strip_ns(child.tag)
        identity = f"{child.get('id', '')} {child.get('class', '')}".lower()
        fill = (child.get("fill") or "").lower()
        if tag == "style" or (tag == "rect" and "shadow" in identity and fill.startswith("#000")):
            parent.remove(child)
            continue
        remove_styles_and_shadows(child)


def apply_frame(
    root: ET.Element,
    classes: dict[str, ClassRule],
    keyframes: dict[str, list[Keyframe]],
    phase: int,
    fps: int,
) -> None:
    defs = collect_defs(root)
    remove_styles_and_shadows(root)

    for element in iter_elements(root):
        transform = Transform()
        opacity: float | None = None
        origin: tuple[float, float] | None = None
        animated = False

        for class_name in element_classes(element):
            rule = classes.get(class_name)
            if not rule:
                continue
            if rule.base_opacity is not None and opacity is None:
                opacity = rule.base_opacity
            if rule.animation:
                delay = element_delay_frames(element, rule, fps)
                pct = animation_pct(phase, rule.animation, delay)
                frames = keyframes[rule.animation.name]
                transform = Transform(
                    transform.tx
                    + sample_keyframes(frames, pct, rule.animation.timing, "tx", 0.0),
                    transform.ty
                    + sample_keyframes(frames, pct, rule.animation.timing, "ty", 0.0),
                    transform.sx
                    * sample_keyframes(frames, pct, rule.animation.timing, "sx", 1.0),
                    transform.sy
                    * sample_keyframes(frames, pct, rule.animation.timing, "sy", 1.0),
                    transform.rot
                    + sample_keyframes(frames, pct, rule.animation.timing, "rot", 0.0),
                )
                opacity = sample_keyframes(
                    frames,
                    pct,
                    rule.animation.timing,
                    "opacity",
                    opacity if opacity is not None else 1.0,
                )
                origin = resolve_origin(element, rule, defs) or origin
                animated = True

        if animated:
            transform_attr = transform_to_svg(transform, origin)
            existing = element.get("transform")
            if transform_attr:
                element.set("transform", f"{existing} {transform_attr}" if existing else transform_attr)
        if opacity is not None:
            style = style_declarations(element)
            style.pop("opacity", None)
            style_text = "; ".join(f"{name}: {value}" for name, value in style.items() if not name.startswith("--"))
            opacity_text = f"opacity: {fmt_num(opacity)}"
            element.set("style", f"{style_text}; {opacity_text}" if style_text else opacity_text)


def compile_svg(input_path: Path, output_dir: Path, fps: int) -> int:
    source = input_path.read_text(encoding="utf-8")
    classes, keyframes = parse_css(source, fps)
    frame_count = frame_count_for(classes)
    if frame_count <= 1:
        raise ValueError(f"{input_path} does not contain supported animation rules")

    output_dir.mkdir(parents=True, exist_ok=True)
    for old_frame in output_dir.glob("frame-*.svg"):
        old_frame.unlink()

    tree = ET.ElementTree(ET.fromstring(source))
    width = len(str(frame_count - 1))
    for phase in range(frame_count):
        frame_root = copy.deepcopy(tree.getroot())
        apply_frame(frame_root, classes, keyframes, phase, fps)
        data = ET.tostring(frame_root, encoding="unicode")
        (output_dir / f"frame-{phase:0{width}d}.svg").write_text(data + "\n", encoding="utf-8")

    manifest = {
        "source": str(input_path),
        "fps": fps,
        "frame_count": frame_count,
        "generated_by": "scripts/compile_animated_svg.py",
    }
    (output_dir / "manifest.json").write_text(
        json.dumps(manifest, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    return frame_count


def default_output_dir(input_path: Path) -> Path:
    name = input_path.name
    if name.startswith("clawd-"):
        name = name[len("clawd-") :]
    if name.endswith(".svg"):
        name = name[: -len(".svg")]
    return input_path.parent / "generated" / name


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("svg", nargs="+", type=Path, help="Animated SVG asset(s) to compile.")
    parser.add_argument("--fps", type=int, default=20, help="Output frames per second.")
    parser.add_argument(
        "--output",
        type=Path,
        help="Output directory. Only valid when compiling one SVG.",
    )
    args = parser.parse_args()

    if args.output and len(args.svg) != 1:
        parser.error("--output can only be used with one SVG input")

    for svg_path in args.svg:
        output_dir = args.output or default_output_dir(svg_path)
        frame_count = compile_svg(svg_path, output_dir, args.fps)
        print(f"{svg_path} -> {output_dir} ({frame_count} frames)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
