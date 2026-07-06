#!/usr/bin/env python3
import os
import math
import xml.etree.ElementTree as ET

def main():
    W = 24
    H = 20
    DX = 4
    DY = 4

    CLAW_PET_PATH = "/home/quang/Downloads/clawd-pet/public/pets"

    # Color mapping to C palette index
    COLOR_MAP = {
        "#DE886D": 1, # Body
        "#de886d": 1,
        "#000000": 2, # Eyes / outlines
        "#000": 2,
        "#444444": 3, # Laptop base
        "#444": 3,
        "#555555": 3, # Headphones inner
        "#555": 3,
        "#333333": 4, # Screen frame / headphones band
        "#333": 4,
        "#1a1a2e": 5, # Screen bg
        "#0082FC": 6, # Blue code / brackets
        "#0082fc": 6,
        "#40C4FF": 6, # Light blue packets
        "#40c4ff": 6,
        "#44FF44": 7, # Green code
        "#44ff44": 7,
        "#FFD700": 8, # Gold sparkles / notes
        "#ffd700": 8,
        "#F06292": 9, # Blush pink
        "#f06292": 9,
        "#FFFFFF": 10, # White logo
        "#ffffff": 10,
    }

    def get_color_val(fill_str):
        if not fill_str:
            return 0
        fill_str = fill_str.strip()
        # Default fallback
        if fill_str in COLOR_MAP:
            return COLOR_MAP[fill_str]
        # Match colors like #888, #fff, etc.
        if fill_str.startswith("#"):
            return 3 # default to grey
        return 0

    def parse_rect(node, groups, group_offsets, override_arms=False):
        x = float(node.get("x", 0))
        y = float(node.get("y", 0))
        w = float(node.get("width", 1))
        h = float(node.get("height", 1))
        fill = node.get("fill", "")

        # Inherit fill from groups if not set
        if not fill:
            for g in reversed(groups):
                g_fill = g.get("fill")
                if g_fill:
                    fill = g_fill
                    break

        # Ignore shadow
        node_id = node.get("id", "")
        if node_id == "ground-shadow":
            return []

        # Check if node or parents are in groups we want to offset
        ox, oy = 0, 0
        is_left_arm = (node_id == "left-arm")
        is_right_arm = (node_id == "right-arm")

        for g in groups:
            g_class = g.get("class", "")
            g_id = g.get("id", "")
            
            # Apply offsets based on class or ID matches
            if g_class in group_offsets:
                dx, dy = group_offsets[g_class]
                ox += dx
                oy += dy
            if g_id in group_offsets:
                dx, dy = group_offsets[g_id]
                ox += dx
                oy += dy
            
            # Identify arm groups by class
            if g_class == "arm-l" or g_id == "left-arm":
                is_left_arm = True
            if g_class == "arm-r" or g_id == "right-arm":
                is_right_arm = True

        # Override arm coordinates for waving arms up in jumping/done states
        if override_arms:
            if is_left_arm:
                # Left arm up (pointing up-left)
                return [
                    {"x": 1 + DX + ox, "y": 6 + DY + oy, "val": 1},
                    {"x": 1 + DX + ox, "y": 7 + DY + oy, "val": 1},
                    {"x": 2 + DX + ox, "y": 7 + DY + oy, "val": 1},
                ]
            elif is_right_arm:
                # Right arm up (pointing up-right)
                return [
                    {"x": 12 + DX + ox, "y": 6 + DY + oy, "val": 1},
                    {"x": 12 + DX + ox, "y": 7 + DY + oy, "val": 1},
                    {"x": 11 + DX + ox, "y": 7 + DY + oy, "val": 1},
                ]

        val = get_color_val(fill)
        if val == 0:
            return []

        rects = []
        # Rasterize rectangle into pixels
        rx_start = int(round(x))
        ry_start = int(round(y))
        rw = int(round(w))
        rh = int(round(h))
        # Ensure minimum size of 1
        if rw <= 0: rw = 1
        if rh <= 0: rh = 1

        for r in range(ry_start, ry_start + rh):
            for c in range(rx_start, rx_start + rw):
                rects.append({
                    "x": c + DX + int(round(ox)),
                    "y": r + DY + int(round(oy)),
                    "val": val
                })
        return rects

    def parse_path(node, groups, group_offsets):
        # We only have path in sparkles: forming a cross particle
        # We can detect sparkles and render them or just check fill
        d = node.get("d", "")
        fill = node.get("fill", "")
        if not fill:
            for g in reversed(groups):
                g_fill = g.get("fill")
                if g_fill:
                    fill = g_fill
                    break
        val = get_color_val(fill)
        if val == 0:
            return []

        # Check if node or parents are offset
        ox, oy = 0, 0
        for g in groups:
            g_class = g.get("class", "")
            g_id = g.get("id", "")
            if g_class in group_offsets:
                dx, dy = group_offsets[g_class]
                ox += dx
                oy += dy
            if g_id in group_offsets:
                dx, dy = group_offsets[g_id]
                ox += dx
                oy += dy

        # Sparkle path: M -0.5,-1.5 h1 v1 h-1 z ...
        # Standard cross offset relative to use X, Y
        # Since we draw sparkles in C, we can just ignore path sparkles to keep array clean
        return []

    def rasterize_svg(filepath, group_offsets, override_arms=False, is_blink=False):
        grid = [[0 for _ in range(W)] for _ in range(H)]
        
        # Traverse XML
        tree = ET.parse(filepath)
        root = tree.getroot()
        
        elements = []
        def traverse(node, current_groups):
            tag = node.tag.split("}")[-1]
            node_groups = list(current_groups)
            if tag == "g":
                node_groups.append(node)
            if tag == "rect":
                elements.append((node, node_groups))
            for child in node:
                traverse(child, node_groups)
                
        traverse(root, [])

        for node, groups in elements:
            # Parse rect
            pixels = parse_rect(node, groups, group_offsets, override_arms)
            for p in pixels:
                x, y, val = p["x"], p["y"], p["val"]
                if is_blink and val == 2:
                    # Squished eyes: replace 2-high black eyes at Y=8..9 with a 1-high flat eye at Y=9
                    # Default eyes are at x=4, y=8 and x=10, y=8. Shifted by DX=4, DY=4, they are at X=8, Y=12.
                    # If this pixel is on the top half of the eye (Y=12), replace it with body color C1 (1).
                    if y == 12:
                        grid[y][x] = 1
                    else:
                        grid[y][x] = val
                else:
                    if 0 <= y < H and 0 <= x < W:
                        grid[y][x] = val
        return grid

    # Path to SVG files
    static_svg = os.path.join(CLAW_PET_PATH, "clawd-static-base.svg")
    walk_svg = os.path.join(CLAW_PET_PATH, "clawd-crab-walking.svg")
    happy_svg = os.path.join(CLAW_PET_PATH, "clawd-happy.svg")
    sleep_svg = os.path.join(CLAW_PET_PATH, "clawd-sleeping.svg")
    yawn_svg = os.path.join(CLAW_PET_PATH, "clawd-yawning.svg")
    confused_svg = os.path.join(CLAW_PET_PATH, "clawd-confused.svg")
    coding_svg = os.path.join(CLAW_PET_PATH, "clawd-coding.svg")
    music_svg = os.path.join(CLAW_PET_PATH, "clawd-music.svg")
    loading_svg = os.path.join(CLAW_PET_PATH, "clawd-loading.svg")
    typing_svg = os.path.join(CLAW_PET_PATH, "clawd-working-typing.svg")

    # Verify files exist
    for f in [static_svg, walk_svg, happy_svg, sleep_svg, yawn_svg, confused_svg, coding_svg, music_svg, loading_svg, typing_svg]:
        if not os.path.exists(f):
            print(f"Error: {f} not found!")
            return

    # Rasterize each frame
    print("Rasterizing static base / idle...")
    grid_idle = rasterize_svg(static_svg, {})
    
    print("Rasterizing blink...")
    grid_blink = rasterize_svg(static_svg, {}, is_blink=True)

    print("Rasterizing walk 1...")
    # Walk 1: leg-a left X=-2, leg-b right X=+2, body-anim down Y=+1, eyes X=-2
    grid_walk1 = rasterize_svg(walk_svg, {
        "leg-a": (-2, 0),
        "leg-b": (2, 0),
        "body-anim": (0, 1),
        "eyes-anim": (-2, 0)
    })

    print("Rasterizing walk 2...")
    # Walk 2: leg-a right X=+2, leg-b left X=-2, body-anim default Y=0, eyes X=-2
    grid_walk2 = rasterize_svg(walk_svg, {
        "leg-a": (2, 0),
        "leg-b": (-2, 0),
        "body-anim": (0, 0),
        "eyes-anim": (-2, 0)
    })

    print("Rasterizing jump...")
    # Jump: body up Y=-4, arms waving up
    grid_jump = rasterize_svg(happy_svg, {
        "bounce-anim": (0, -4)
    }, override_arms=True)

    print("Rasterizing sleep...")
    grid_sleep = rasterize_svg(sleep_svg, {})

    print("Rasterizing sit...")
    grid_sit = rasterize_svg(yawn_svg, {})

    print("Rasterizing thinking...")
    grid_thinking = rasterize_svg(confused_svg, {})

    print("Rasterizing done...")
    # Done: body default Y=0, arms waving up
    grid_done = rasterize_svg(happy_svg, {}, override_arms=True)

    print("Rasterizing coding...")
    grid_coding = rasterize_svg(coding_svg, {})

    def rasterize_music_frame(body_offset_y, note_offsets, leg_offsets):
        walk_offsets = {
            "leg-a": (leg_offsets[0], 0),
            "leg-b": (leg_offsets[1], 0),
            "body-anim": (0, body_offset_y),
            "eyes-anim": (-2, 0)
        }
        grid = rasterize_svg(walk_svg, walk_offsets)

        def set_pixel(x, y, val):
            if 0 <= x < W and 0 <= y < H:
                grid[y][x] = val

        by = DY + body_offset_y
        bx = DX
        for x in range(1, 14):
            set_pixel(bx + x, by + 5, 4)
        for y in range(6, 9):
            for x in range(0, 2):
                set_pixel(bx + x, by + y, 4)
        for y in range(7, 9):
            for x in range(0, 2):
                set_pixel(bx + x, by + y, 3)
        for y in range(6, 9):
            for x in range(13, 15):
                set_pixel(bx + x, by + y, 4)
        for y in range(7, 9):
            for x in range(13, 15):
                set_pixel(bx + x, by + y, 3)

        n1_ox, n1_oy = note_offsets["note1"]
        for y in range(2, 5):
            set_pixel(DX + 15 + n1_ox, DY + y + n1_oy, 8)
        for y in range(1, 3):
            set_pixel(DX + 16 + n1_ox, DY + y + n1_oy, 8)

        n2_ox, n2_oy = note_offsets["note2"]
        for y in range(0, 3):
            set_pixel(DX - 2 + n2_ox, DY + y + n2_oy, 8)
        for y in range(-1, 1):
            set_pixel(DX - 1 + n2_ox, DY + y + n2_oy, 8)

        n3_ox, n3_oy = note_offsets["note3"]
        for y in range(-3, 0):
            set_pixel(DX + 8 + n3_ox, DY + y + n3_oy, 8)
        for y in range(-4, -2):
            set_pixel(DX + 9 + n3_ox, DY + y + n3_oy, 8)

        return grid

    print("Rasterizing music 1...")
    grid_music1 = rasterize_music_frame(1, {
        "note1": (0, 0),
        "note2": (0, -2),
        "note3": (0, -4)
    }, (-2, 2))

    print("Rasterizing music 2...")
    grid_music2 = rasterize_music_frame(0, {
        "note1": (0, -3),
        "note2": (0, 0),
        "note3": (0, -1)
    }, (2, -2))

    def rasterize_loading_frame(active_idx):
        grid = [[0 for _ in range(W)] for _ in range(H)]
        tree = ET.parse(loading_svg)
        root = tree.getroot()
        elements = []
        def traverse(node, current_groups):
            tag = node.tag.split("}")[-1]
            node_groups = list(current_groups)
            if tag == "g":
                node_groups.append(node)
            node_class = node.get("class", "")
            if tag == "rect" and "orb" not in node_class:
                elements.append((node, node_groups))
            for child in node:
                traverse(child, node_groups)
        traverse(root, [])
        for node, groups in elements:
            pixels = parse_rect(node, groups, {})
            for p in pixels:
                x, y, val = p["x"], p["y"], p["val"]
                if 0 <= y < H and 0 <= x < W:
                    grid[y][x] = val
        orb_coords = [(4, 1), (8, 0), (12, 1)]
        for i, (ox, oy) in enumerate(orb_coords):
            gx = DX + ox
            gy = DY + oy
            if i == active_idx:
                for dy_ in range(2):
                    for dx_ in range(2):
                        if 0 <= gy + dy_ < H and 0 <= gx + dx_ < W:
                            grid[gy + dy_][gx + dx_] = 6
            else:
                if 0 <= gy < H and 0 <= gx < W:
                    grid[gy][gx] = 6
        return grid

    print("Rasterizing loading 1...")
    grid_loading1 = rasterize_loading_frame(0)
    print("Rasterizing loading 2...")
    grid_loading2 = rasterize_loading_frame(1)
    print("Rasterizing loading 3...")
    grid_loading3 = rasterize_loading_frame(2)

    def rasterize_typing_frame(frame_num):
        grid = [[0 for _ in range(W)] for _ in range(H)]
        tree = ET.parse(typing_svg)
        root = tree.getroot()

        phase = (frame_num % 4) / 4.0
        body_jitter_y = 0.5 if frame_num % 2 else 0.0
        left_arm_angles = [70, 110, 80, 100]
        right_arm_angles = [-80, -100, -70, -110]
        eyes_dx_values = [-2, -1, 0, 2]
        data_delays = {
            "d1": 0.0,
            "d2": 0.3,
            "d3": 0.6,
            "d4": 0.8,
            "d5": 0.1,
            "d6": 0.4,
            "d7": 0.7,
        }

        def mat_identity():
            return (1.0, 0.0, 0.0, 1.0, 0.0, 0.0)

        def mat_mul(m1, m2):
            a1, b1, c1, d1, e1, f1 = m1
            a2, b2, c2, d2, e2, f2 = m2
            return (
                a1 * a2 + c1 * b2,
                b1 * a2 + d1 * b2,
                a1 * c2 + c1 * d2,
                b1 * c2 + d1 * d2,
                a1 * e2 + c1 * f2 + e1,
                b1 * e2 + d1 * f2 + f1,
            )

        def mat_translate(tx, ty):
            return (1.0, 0.0, 0.0, 1.0, tx, ty)

        def mat_rotate(degrees, cx, cy):
            radians = math.radians(degrees)
            cos_v = math.cos(radians)
            sin_v = math.sin(radians)
            rot = (cos_v, sin_v, -sin_v, cos_v, 0.0, 0.0)
            return mat_mul(mat_mul(mat_translate(cx, cy), rot), mat_translate(-cx, -cy))

        def transform_point(matrix, x, y):
            a, b, c, d, e, f = matrix
            return (a * x + c * y + e + DX, b * x + d * y + f + DY)

        def parse_translate(transform):
            if not transform or not transform.startswith("translate("):
                return mat_identity()
            values = transform[len("translate("):].rstrip(")").replace(",", " ").split()
            if not values:
                return mat_identity()
            tx = float(values[0])
            ty = float(values[1]) if len(values) > 1 else 0.0
            return mat_translate(tx, ty)

        def class_names(node):
            return set((node.get("class") or "").split())

        def animated_group_transform(node):
            classes = class_names(node)
            transform = mat_identity()
            if "body-jitter" in classes:
                transform = mat_mul(transform, mat_translate(0.0, body_jitter_y))
            if "arm-l-type" in classes:
                transform = mat_mul(transform, mat_rotate(left_arm_angles[frame_num % 4], 2.0, 10.0))
            if "arm-r-type" in classes:
                transform = mat_mul(transform, mat_rotate(right_arm_angles[frame_num % 4], 13.0, 10.0))
            if "eyes-read" in classes:
                transform = mat_mul(transform, mat_translate(eyes_dx_values[frame_num % 4], 0.0))
            return transform

        def point_in_polygon(px, py, points):
            inside = False
            j = len(points) - 1
            for i in range(len(points)):
                xi, yi = points[i]
                xj, yj = points[j]
                if ((yi > py) != (yj > py)) and (
                    px < (xj - xi) * (py - yi) / ((yj - yi) or 1e-9) + xi
                ):
                    inside = not inside
                j = i
            return inside

        def set_pixel(x, y, val):
            if 0 <= x < W and 0 <= y < H:
                grid[y][x] = val

        def draw_rect(matrix, x, y, w, h, val):
            points = [
                transform_point(matrix, x, y),
                transform_point(matrix, x + w, y),
                transform_point(matrix, x + w, y + h),
                transform_point(matrix, x, y + h),
            ]
            min_x = max(0, int(math.floor(min(p[0] for p in points))) - 1)
            max_x = min(W - 1, int(math.ceil(max(p[0] for p in points))) + 1)
            min_y = max(0, int(math.floor(min(p[1] for p in points))) - 1)
            max_y = min(H - 1, int(math.ceil(max(p[1] for p in points))) + 1)
            for py in range(min_y, max_y + 1):
                for px in range(min_x, max_x + 1):
                    if point_in_polygon(px + 0.5, py + 0.5, points):
                        set_pixel(px, py, val)

        def draw_circle(matrix, cx, cy, radius, val):
            center_x, center_y = transform_point(matrix, cx, cy)
            min_x = max(0, int(math.floor(center_x - radius)))
            max_x = min(W - 1, int(math.ceil(center_x + radius)))
            min_y = max(0, int(math.floor(center_y - radius)))
            max_y = min(H - 1, int(math.ceil(center_y + radius)))
            for py in range(min_y, max_y + 1):
                for px in range(min_x, max_x + 1):
                    if (px + 0.5 - center_x) ** 2 + (py + 0.5 - center_y) ** 2 <= radius ** 2:
                        set_pixel(px, py, val)

        elements = []
        def traverse(node, current_groups, current_matrix):
            tag = node.tag.split("}")[-1]
            if tag == "defs":
                return
            node_groups = list(current_groups)
            node_matrix = current_matrix
            if tag == "g":
                node_groups.append(node)
                node_matrix = mat_mul(node_matrix, parse_translate(node.get("transform")))
                node_matrix = mat_mul(node_matrix, animated_group_transform(node))
            if tag == "rect" or tag == "use" or tag == "circle":
                elements.append((node, node_groups, node_matrix))
            for child in node:
                traverse(child, node_groups, node_matrix)
        traverse(root, [], mat_identity())

        for node, groups, matrix in elements:
            tag = node.tag.split("}")[-1]
            node_id = node.get("id", "")

            if tag == "rect":
                if node_id == "ground-shadow":
                    continue

                x = float(node.get("x", 0))
                y = float(node.get("y", 0))
                w = float(node.get("width", 1))
                h = float(node.get("height", 1))
                fill = node.get("fill", "")
                if not fill:
                    for g in reversed(groups):
                        g_fill = g.get("fill")
                        if g_fill:
                            fill = g_fill
                            break
                            
                val = get_color_val(fill)
                if val == 0:
                    continue
                draw_rect(matrix, x, y, w, h, val)

            elif tag == "circle":
                cx = float(node.get("cx", 0))
                cy = float(node.get("cy", 0))
                r = float(node.get("r", 1))
                fill = node.get("fill", "")
                val = get_color_val(fill)
                if val == 0:
                    continue
                draw_circle(matrix, cx, cy, r, val)

            elif tag == "use":
                classes = class_names(node)
                delay = next((data_delays[name] for name in classes if name in data_delays), 0.0)
                progress = (phase - delay) % 1.0
                if progress < 0.08 or progress > 0.88:
                    continue
                x = float(node.get("x", 0))
                y = float(node.get("y", 0)) - 15.0 * progress
                scale = 0.5 + 0.7 * progress
                draw_rect(matrix, x, y, 1.5 * scale, 1.5 * scale, 6)

        return grid

    print("Rasterizing typing 1...")
    grid_typing1 = rasterize_typing_frame(0)
    print("Rasterizing typing 2...")
    grid_typing2 = rasterize_typing_frame(1)
    print("Rasterizing typing 3...")
    grid_typing3 = rasterize_typing_frame(2)
    print("Rasterizing typing 4...")
    grid_typing4 = rasterize_typing_frame(3)

    # C writer function
    def grid_to_c_array(grid, name):
        lines = []
        lines.append(f"static const unsigned char {name}[SPR_H][SPR_W] = {{")
        for row in grid:
            row_str = ",".join(str(val) for val in row)
            lines.append(f"    {{ {row_str} }},")
        lines.append("};")
        return "\n".join(lines)

    # Write C header
    out_path = "src/mascot_frames.h"
    with open(out_path, "w") as f:
        f.write("/* Automatically generated by convert_mascot.py. Do not edit. */\n")
        f.write("#pragma once\n\n")
        
        f.write(grid_to_c_array(grid_walk1, "spr_walk1"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_walk2, "spr_walk2"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_idle, "spr_idle"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_blink, "spr_blink"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_jump, "spr_jump"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_sleep, "spr_sleep"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_sit, "spr_sit"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_thinking, "spr_thinking"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_done, "spr_done"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_coding, "spr_coding"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_music1, "spr_music1"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_music2, "spr_music2"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_loading1, "spr_loading1"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_loading2, "spr_loading2"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_loading3, "spr_loading3"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_typing1, "spr_typing1"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_typing2, "spr_typing2"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_typing3, "spr_typing3"))
        f.write("\n\n")
        f.write(grid_to_c_array(grid_typing4, "spr_typing4"))
        f.write("\n")

    print("Successfully wrote mascot frames to src/mascot_frames.h!")

if __name__ == "__main__":
    main()
