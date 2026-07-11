use regex::Regex;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub fn markdown_to_display_text(input: &str) -> String {
    let mut text = input.replace("\r\n", "\n").replace('\r', "\n");
    let fence = Regex::new(r"(?m)^```[^\n]*\n?|```$").unwrap();
    text = fence.replace_all(&text, "").into_owned();
    let image = Regex::new(r"!\[([^\]]*)\]\([^)]+\)").unwrap();
    text = image.replace_all(&text, "$1").into_owned();
    let link = Regex::new(r"\[([^\]]+)\]\(([^)]+)\)").unwrap();
    text = link
        .replace_all(&text, |caps: &regex::Captures<'_>| {
            let label = caps.get(1).unwrap().as_str().trim();
            let url = caps.get(2).unwrap().as_str().trim();
            if label == url {
                label.to_string()
            } else {
                format!("{label} ({url})")
            }
        })
        .into_owned();
    text = strip_inline_markdown(&text);

    let raw: Vec<_> = text.lines().collect();
    let mut lines = Vec::new();
    let mut index = 0;
    let heading = Regex::new(r"^\s{0,3}#{1,6}\s+").unwrap();
    let quote = Regex::new(r"^\s{0,3}>\s?").unwrap();
    let list_item = Regex::new(r"^(\s*)[-*+]\s+(?:\[[ xX]\]\s+)?").unwrap();
    while index < raw.len() {
        if index + 1 < raw.len()
            && parse_table_row(raw[index]).is_some()
            && is_table_separator(raw[index + 1])
        {
            let mut rows = vec![parse_table_row(raw[index]).unwrap()];
            index += 2;
            while index < raw.len() {
                let Some(row) = parse_table_row(raw[index]) else {
                    break;
                };
                rows.push(row);
                index += 1;
            }
            lines.extend(format_table(&rows));
            continue;
        }
        let mut line = raw[index].trim_end().to_string();
        index += 1;
        if is_horizontal_rule(&line) {
            continue;
        }
        line = heading.replace(&line, "").into_owned();
        line = quote.replace(&line, "").into_owned();
        line = list_item.replace(&line, "$1- ").into_owned();
        lines.push(line);
    }
    let mut output = lines.join("\n");
    while output.contains("\n\n\n") {
        output = output.replace("\n\n\n", "\n\n");
    }
    output.trim().to_string()
}

pub fn strip_inline_markdown(input: &str) -> String {
    let mut text = input.to_string();
    for pattern in [
        r"`([^`]+)`",
        r"\*\*([^*]+)\*\*",
        r"__([^_]+)__",
        r"~~([^~]+)~~",
        r"\*([^*\n]+)\*",
        r"_([^_\n]+)_",
    ] {
        text = Regex::new(pattern)
            .unwrap()
            .replace_all(&text, "$1")
            .into_owned();
    }
    text
}

fn is_table_separator(line: &str) -> bool {
    let value = line.trim().trim_matches('|');
    let cells: Vec<_> = value.split('|').map(str::trim).collect();
    cells.len() >= 2
        && cells.iter().all(|cell| {
            let cell = cell.trim_matches(':');
            cell.len() >= 3 && cell.chars().all(|character| character == '-')
        })
}

fn parse_table_row(line: &str) -> Option<Vec<String>> {
    if !line.contains('|') {
        return None;
    }
    let value = line.trim().trim_matches('|');
    let cells: Vec<_> = value
        .split('|')
        .map(|cell| strip_inline_markdown(cell.trim()))
        .collect();
    (cells.len() >= 2).then_some(cells)
}

fn format_table(rows: &[Vec<String>]) -> Vec<String> {
    if rows.is_empty() {
        return Vec::new();
    }
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut widths = (0..columns)
        .map(|column| {
            rows.iter()
                .filter_map(|row| row.get(column))
                .map(|cell| UnicodeWidthStr::width(cell.as_str()))
                .max()
                .unwrap_or(0)
                .max(4)
        })
        .collect::<Vec<_>>();
    let available = 88usize.saturating_sub(columns * 3 + 1).max(columns * 4);
    while widths.iter().sum::<usize>() > available {
        let Some((index, _)) = widths
            .iter()
            .enumerate()
            .filter(|(_, width)| **width > 4)
            .max_by_key(|(_, width)| **width)
        else {
            break;
        };
        widths[index] -= 1;
    }
    let border = |left: char, middle: char, right: char| {
        let body = widths
            .iter()
            .map(|width| "─".repeat(width + 2))
            .collect::<Vec<_>>()
            .join(&middle.to_string());
        format!("{left}{body}{right}")
    };
    let mut output = vec![border('┌', '┬', '┐')];
    for (row_index, row) in rows.iter().enumerate() {
        let cells = (0..columns)
            .map(|column| {
                let cell = row.get(column).map(String::as_str).unwrap_or_default();
                let fitted = fit_width(cell, widths[column]);
                let padding =
                    widths[column].saturating_sub(UnicodeWidthStr::width(fitted.as_str()));
                format!(" {fitted}{} ", " ".repeat(padding))
            })
            .collect::<Vec<_>>();
        output.push(format!("│{}│", cells.join("│")));
        if row_index == 0 && rows.len() > 1 {
            output.push(border('├', '┼', '┤'));
        }
    }
    output.push(border('└', '┴', '┘'));
    output
}

fn fit_width(value: &str, width: usize) -> String {
    if UnicodeWidthStr::width(value) <= width {
        return value.to_string();
    }
    let mut result = String::new();
    let mut used = 0;
    for character in value.chars() {
        let character_width = UnicodeWidthChar::width(character).unwrap_or(0);
        if used + character_width > width.saturating_sub(1) {
            break;
        }
        result.push(character);
        used += character_width;
    }
    result.push('…');
    result
}

fn is_horizontal_rule(line: &str) -> bool {
    let compact: String = line
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    compact.len() >= 3
        && compact
            .chars()
            .all(|character| character == '-' || character == '*' || character == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_markdown_and_unicode_table_for_native_bubble() {
        let output = markdown_to_display_text(
            "# Result\n\n| Name | 値 |\n|---|---|\n| **alpha** | 東京 |\n",
        );
        assert!(output.starts_with("Result"));
        assert!(output.contains("┌"));
        assert!(output.contains("alpha"));
        assert!(!output.contains("**"));
    }
}
