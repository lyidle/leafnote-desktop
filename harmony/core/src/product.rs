use super::{flag, markdown, registry::Plugin};
use anyhow::{Result, bail};

#[derive(Default)]
pub(super) struct Product;

fn editable(raw: &str) -> String {
    raw.strip_prefix('\u{feff}')
        .unwrap_or(raw)
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

fn merge(raw: &str, body: &str) -> String {
    if editable(raw) == body {
        return raw.into();
    }
    let prefix = if raw.starts_with('\u{feff}') {
        "\u{feff}"
    } else {
        ""
    };
    let sep = if raw.contains("\r\n") {
        "\r\n"
    } else if raw.contains('\r') {
        "\r"
    } else {
        "\n"
    };
    format!("{prefix}{}", editable(body).replace('\n', sep))
}

fn title(text: &str) -> String {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(|line| line.trim().trim_start_matches('#').trim())
        .find(|line| !line.is_empty())
        .unwrap_or("未命名")
        .chars()
        .take(72)
        .collect()
}

fn file_name(text: &str) -> String {
    let value: String = text
        .chars()
        .take(56)
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = value.trim_matches([' ', '.']);
    let clean = if clean.is_empty() { "未命名" } else { clean };
    let stem = clean
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "NUL" | "AUX" | "PRN")
        || (1..=9).any(|i| stem == format!("COM{i}") || stem == format!("LPT{i}"));
    format!("{}{clean}.md", if reserved { "_" } else { "" })
}

impl Product {
    pub(super) fn apply(item: &Plugin, now: &str) -> String {
        let (date, time) = now.split_once(' ').unwrap_or((now, ""));
        item.content
            .replace("\\n", "\n")
            .replace("{{date}}", date)
            .replace("{{time}}", time)
    }

    pub(super) fn request(&mut self, op: &str, a: &str, b: &str, number: i64) -> Result<String> {
        Ok(match op {
            "valid" => flag(a.len() <= 2 * 1024 * 1024 && !a.contains('\0')).into(),
            "open" => editable(a),
            "merge" => merge(a, b),
            "title" => title(a),
            "filename" => file_name(a),
            "blocks" => markdown::blocks(a),
            "toggleTask" => markdown::toggle(a, number),
            _ => bail!("Unknown operation"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_bom_and_original_line_breaks() {
        let raw = "\u{feff}# 🌙\r\n- [ ] 买菜\r\n";
        assert_eq!(merge(raw, &editable(raw)), raw);
        assert_eq!(merge(raw, "# 🌙\n- [x] 买菜\n"), raw.replace("[ ]", "[x]"));
        assert_eq!(file_name("con"), "_con.md");
        assert_eq!(title(raw), "🌙");
    }
}
