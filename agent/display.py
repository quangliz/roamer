import re
import unicodedata

def content_to_text(content) -> str:
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        parts = []
        for item in content:
            if isinstance(item, dict) and "text" in item:
                parts.append(str(item["text"]))
            else:
                parts.append(str(item))
        return "".join(parts)
    return "" if content is None else str(content)

def strip_inline_markdown(text: str) -> str:
    text = re.sub(r"`([^`]+)`", r"\1", text)
    text = re.sub(r"\*\*([^*]+)\*\*", r"\1", text)
    text = re.sub(r"__([^_]+)__", r"\1", text)
    text = re.sub(r"~~([^~]+)~~", r"\1", text)
    text = re.sub(r"(?<!\*)\*([^*\n]+)\*(?!\*)", r"\1", text)
    text = re.sub(r"(?<!_)_([^_\n]+)_(?!_)", r"\1", text)
    return text

def display_width(text: str) -> int:
    # Fast-path for ASCII strings to bypass expensive unicodedata lookups
    if text.isascii():
        return len(text)
    width = 0
    for ch in text:
        if unicodedata.combining(ch):
            continue
        width += 2 if unicodedata.east_asian_width(ch) in ("F", "W") else 1
    return width

def fit_display_width(text: str, width: int) -> str:
    if display_width(text) <= width:
        return text
    if width <= 1:
        return text[:width]
    out = []
    used = 0
    for ch in text:
        char_w = 2 if ord(ch) >= 0x1100 else 1
        if used + char_w > width - 1:
            break
        out.append(ch)
        used += char_w
    return "".join(out) + "…"

def pad_display_width(text: str, width: int) -> str:
    return text + (" " * max(0, width - display_width(text)))

def is_markdown_table_separator(line: str) -> bool:
    stripped = line.strip()
    return bool(re.match(r"^\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)+\|?$", stripped))

def parse_markdown_table_row(line: str):
    stripped = line.strip()
    if "|" not in stripped:
        return None
    if stripped.startswith("|"):
        stripped = stripped[1:]
    if stripped.endswith("|"):
        stripped = stripped[:-1]
    cells = [strip_inline_markdown(cell.strip()) for cell in stripped.split("|")]
    if len(cells) < 2:
        return None
    return cells

def format_markdown_table(rows: list[list[str]]) -> list[str]:
    if not rows:
        return []
    col_count = max(len(row) for row in rows)
    normalized = [row + [""] * (col_count - len(row)) for row in rows]
    max_total_width = 88
    min_col_width = 8
    widths = []
    for idx in range(col_count):
        widths.append(max(min_col_width, max(display_width(row[idx]) for row in normalized)))

    available = max_total_width - ((3 * col_count) + 1)
    if available < col_count * min_col_width:
        available = col_count * min_col_width
    while sum(widths) > available:
        largest = max(range(col_count), key=lambda i: widths[i])
        if widths[largest] <= min_col_width:
            break
        widths[largest] -= 1

    def border(left: str, middle: str, right: str) -> str:
        return left + middle.join("─" * (width + 2) for width in widths) + right

    def row_line(row: list[str]) -> str:
        cells = []
        for idx in range(col_count):
            cell = fit_display_width(row[idx].strip(), widths[idx])
            cells.append(" " + pad_display_width(cell, widths[idx]) + " ")
        return "│" + "│".join(cells) + "│"

    formatted = [border("┌", "┬", "┐")]
    for row in normalized:
        formatted.append(row_line(row))
        if row is normalized[0] and len(normalized) > 1:
            formatted.append(border("├", "┼", "┤"))
    formatted.append(border("└", "┴", "┘"))
    return formatted

def markdown_to_display_text(text: str) -> str:
    """Convert common Markdown into readable plain text for the tiny bubble UI."""
    text = content_to_text(text)
    text = text.replace("\r\n", "\n").replace("\r", "\n")

    # Code fences keep their contents but drop Markdown fence syntax.
    text = re.sub(r"```[^\n`]*\n?", "", text)
    text = text.replace("```", "")

    # Links/images: keep visible text, include URL only when it adds information.
    text = re.sub(r"!\[([^\]]*)\]\(([^)]+)\)", r"\1", text)

    def replace_link(match):
        label = match.group(1).strip()
        url = match.group(2).strip()
        return label if not url or label == url else f"{label} ({url})"

    text = re.sub(r"\[([^\]]+)\]\(([^)]+)\)", replace_link, text)

    text = strip_inline_markdown(text)

    lines = []
    raw_lines = text.split("\n")
    idx = 0
    while idx < len(raw_lines):
        table_rows = []
        start_idx = idx
        while idx < len(raw_lines):
            raw_table_line = raw_lines[idx]
            if is_markdown_table_separator(raw_table_line):
                idx += 1
                continue
            row = parse_markdown_table_row(raw_table_line)
            if row is None:
                break
            table_rows.append(row)
            idx += 1

        if table_rows and idx > start_idx:
            lines.extend(format_markdown_table(table_rows))
            continue

        raw_line = raw_lines[idx]
        idx += 1
        line = raw_line.rstrip()
        if re.match(r"^\s{0,3}([-*_])(\s*\1){2,}\s*$", line):
            continue
        line = re.sub(r"^\s{0,3}#{1,6}\s+", "", line)
        line = re.sub(r"^\s{0,3}>\s?", "", line)
        line = re.sub(r"^(\s*)[-*+]\s+\[[ xX]\]\s+", r"\1- ", line)
        line = re.sub(r"^(\s*)[-*+]\s+", r"\1- ", line)
        lines.append(line)

    text = "\n".join(lines)
    text = re.sub(r"\n{3,}", "\n\n", text)
    return text.strip()
