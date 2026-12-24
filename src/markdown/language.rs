//! The info word in Markdown is authoritative. Detection is a local,
//! bounded display hint, never a document edit or a request to a service.

#[derive(Clone, Copy, Debug)]
pub struct Language {
    pub id: &'static str,
    pub name: &'static str,
    /// Common file suffix, or the literal file name for convention-based formats.
    pub suffix: &'static str,
    pub aliases: &'static [&'static str],
}

macro_rules! languages {
    ($(($id:literal, $name:literal, $suffix:literal $(, $alias:literal)*)),* $(,)?) => {
        pub const LANGUAGES: &[Language] = &[$(
            Language { id: $id, name: $name, suffix: $suffix, aliases: &[$($alias),*] },
        )*];
    };
}

languages! {
    ("", "自动识别", "auto", "auto", "automatic"),
    ("text", "纯文本", ".txt", "plain", "txt", "plaintext"),
    ("html", "HTML", ".html", "htm", "html5"),
    ("javascript", "JavaScript", ".js", "js", "mjs", "cjs"),
    ("typescript", "TypeScript", ".ts", "ts"),
    ("python", "Python", ".py", "py", "python3", "py3"),
    ("java", "Java", ".java"),
    ("sql", "SQL", ".sql", "mysql", "postgresql", "postgres", "pgsql", "sqlite", "tsql"),
    ("json", "JSON", ".json", "jsonc", "json5"),
    ("css", "CSS", ".css"),
    ("bash", "Bash", ".sh", "sh", "shell", "zsh", "shellscript"),
    ("powershell", "PowerShell", ".ps1", "ps1", "pwsh"),
    ("rust", "Rust", ".rs", "rs"),
    ("go", "Go", ".go", "golang"),
    ("c", "C", ".c"),
    ("cpp", "C++", ".cpp", "c++", "cc", "cxx", "hpp"),
    ("csharp", "C#", ".cs", "cs", "c#"),
    ("yaml", "YAML", ".yaml", "yml"),
    ("xml", "XML", ".xml", "svg", "xsl"),
    ("markdown", "Markdown", ".md", "md", "mdx"),
    ("toml", "TOML", ".toml"),
    ("vue", "Vue", ".vue"),
    ("jsx", "JSX", ".jsx", "react"),
    ("tsx", "TSX", ".tsx"),
    ("scss", "SCSS", ".scss", "sass"),
    ("less", "Less", ".less"),
    ("php", "PHP", ".php"),
    ("kotlin", "Kotlin", ".kt", "kt", "kts"),
    ("swift", "Swift", ".swift"),
    ("ruby", "Ruby", ".rb", "rb"),
    ("dart", "Dart", ".dart"),
    ("lua", "Lua", ".lua"),
    ("r", "R", ".R"),
    ("scala", "Scala", ".scala"),
    ("groovy", "Groovy", ".groovy", "gradle"),
    ("perl", "Perl", ".pl", "pl"),
    ("dockerfile", "Dockerfile", "Dockerfile", "docker"),
    ("diff", "Diff", ".diff", "patch"),
    ("ini", "INI", ".ini", "properties"),
    ("http", "HTTP", ".http", "https"),
    ("handlebars", "Handlebars", ".hbs", "hbs"),
    ("haskell", "Haskell", ".hs", "hs"),
    ("haxe", "Haxe", ".hx", "hx"),
    ("hive", "Hive", ".hql", "hql"),
    ("htaccess", ".htaccess", ".htaccess", "apache"),
    ("nginx", "Nginx", ".conf"),
    ("objective-c", "Objective-C", ".m", "objc", "obj-c"),
    ("matlab", "MATLAB", ".m"),
    ("graphql", "GraphQL", ".graphql", "gql"),
    ("protobuf", "Protocol Buffers", ".proto", "proto"),
    ("vbnet", "Visual Basic", ".vb", "vb", "vb.net"),
    ("batch", "Batch", ".bat", "bat", "cmd"),
    ("latex", "LaTeX", ".tex", "tex"),
    ("mermaid", "Mermaid", ".mmd"),
}

impl Language {
    fn matches(self, word: &str) -> bool {
        self.id.eq_ignore_ascii_case(word)
            || self.name.eq_ignore_ascii_case(word)
            || self.aliases.iter().any(|s| s.eq_ignore_ascii_case(word))
    }
}
pub fn lookup(word: &str) -> Option<Language> {
    LANGUAGES.iter().copied().find(|l| l.matches(word))
}
pub fn canonical(word: &str) -> &str {
    lookup(word).map_or(word, |l| l.id)
}

pub fn choices(query: &str, manual: bool) -> Vec<Language> {
    let query = query.trim().to_ascii_lowercase();
    let mut scored = Vec::new();
    for &l in LANGUAGES {
        if !manual && l.id.is_empty() {
            continue;
        }
        let suffix = l.suffix.to_ascii_lowercase();
        let rank = if query.is_empty() || l.matches(&query) || manual && suffix == query {
            0
        } else if l.id.starts_with(&query) || l.name.to_ascii_lowercase().starts_with(&query) {
            1
        } else if l.aliases.iter().any(|a| a.starts_with(&query)) {
            2
        } else if manual
            && (l.name.to_ascii_lowercase().contains(&query)
                || l.id.contains(&query)
                || suffix.contains(&query)
                || l.aliases.iter().any(|a| a.contains(&query)))
        {
            3
        } else {
            continue;
        };
        scored.push((rank, l));
    }
    scored.sort_by_key(|(score, _)| *score);
    scored.into_iter().map(|(_, l)| l).collect()
}

/// Pasting changes the Markdown source, so require stronger signals than a
/// display hint inside an existing fence. Keep prose and Markdown intact.
pub(super) fn standalone_code(text: &str) -> bool {
    let sample = &text[..text.floor_char_boundary(4096)];
    let s = sample.trim().trim_start_matches('\u{feff}');
    if !s.contains('\n')
        || ["# ", "## ", "> ", "- ", "* "]
            .iter()
            .any(|p| s.starts_with(p))
    {
        return false;
    }
    if text.lines().any(|line| {
        let line = line.trim_start();
        line.starts_with("```") || line.starts_with("~~~")
    }) {
        return false;
    }
    let first = s.lines().next().unwrap_or("");
    match detect(s) {
        "" | "markdown" | "yaml" | "ini" => false,
        "html" | "xml" | "vue" => {
            s.starts_with('<')
                && (s.starts_with("<?")
                    || s.to_ascii_lowercase().starts_with("<!doctype html")
                    || s.contains("</")
                    || s.contains("/>"))
        }
        "sql" => s.contains(';') || s.to_ascii_lowercase().contains("from "),
        "css" => s.contains('{') && s.contains(':') && s.contains(';'),
        "json" => s.starts_with('{') || s.starts_with('['),
        _ => {
            [
                "#!",
                "//",
                "/*",
                "#include",
                "<?php",
                "diff --git ",
                "--- ",
                "FROM ",
            ]
            .iter()
            .any(|p| first.starts_with(p))
                || first.contains(['(', '{', '=', ';'])
                || first.starts_with("import ")
                || first.starts_with("from ") && first.contains(" import ")
        }
    }
}

// Prefer distinctive structures over isolated keywords. Leave ambiguous
// snippets unlabelled; the author can always choose a language or plain text.
pub(super) fn detect(source: &str) -> &'static str {
    let s = source.trim().trim_start_matches('\u{feff}');
    if s.is_empty() {
        return "";
    }
    let first = s.lines().next().unwrap_or("");
    if first.starts_with("#!") {
        for (word, id) in [
            ("python", "python"),
            ("node", "javascript"),
            ("ruby", "ruby"),
            ("pwsh", "powershell"),
            ("sh", "bash"),
            ("perl", "perl"),
        ] {
            if first.contains(word) {
                return id;
            }
        }
    }
    if s.starts_with("<?xml") {
        return "xml";
    }
    if s.starts_with("<?php") {
        return "php";
    }
    if s.starts_with("diff --git ") || s.starts_with("--- ") && s.contains("\n+++ ") {
        return "diff";
    }
    if s.starts_with("syntax = \"proto") {
        return "protobuf";
    }
    if s.contains("<template") && (s.contains("<script") || s.contains("v-")) {
        return "vue";
    }
    let lower = s.to_ascii_lowercase();
    if lower.starts_with('<')
        && lower.split('<').skip(1).any(|tag| {
            let name = tag
                .split([' ', '\t', '\r', '\n', '/', '>'])
                .next()
                .unwrap_or("");
            tag.starts_with("!doctype html")
                || matches!(
                    name,
                    "html"
                        | "head"
                        | "meta"
                        | "body"
                        | "div"
                        | "span"
                        | "title"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                        | "p"
                        | "a"
                        | "ul"
                        | "li"
                        | "ol"
                        | "button"
                        | "input"
                        | "form"
                        | "table"
                        | "style"
                        | "script"
                        | "section"
                        | "main"
                        | "img"
                        | "strong"
                        | "br"
                        | "link"
                        | "article"
                        | "header"
                        | "footer"
                        | "nav"
                        | "label"
                )
        })
    {
        return "html";
    }
    if s.starts_with('<') && (s.contains("</") || s.contains("/>")) {
        return "xml";
    }
    if s.starts_with(['{', '['])
        && (serde_json::from_str::<serde_json::Value>(s).is_ok()
            || s.starts_with('{') && s[1..].trim_start().starts_with('"') && s.contains("\":"))
    {
        return "json";
    }
    if s.contains("println!(")
        || s.contains("let mut ")
        || s.contains("use std::")
        || s.contains("fn main(")
        || s.contains("-> Result<")
    {
        return "rust";
    }
    if s.contains("std::") || s.contains("#include <iostream>") || s.contains("using namespace std")
    {
        return "cpp";
    }
    if s.contains("#include ") || s.contains("printf(") && s.contains("int main(") {
        return "c";
    }
    if s.contains("using System")
        || s.contains("Console.Write")
        || s.contains("namespace ") && s.contains("public class")
    {
        return "csharp";
    }
    if s.contains("System.out.")
        || s.contains("public static void main(")
        || s.contains("import java.")
        || s.contains("public class ")
        || s.contains("@Override")
    {
        return "java";
    }
    if s.contains("fmt.Println(") || s.contains("func main()") || s.starts_with("package main") {
        return "go";
    }
    if s.contains("fun main(") || s.starts_with("import kotlin.") {
        return "kotlin";
    }
    if s.starts_with("import Swift") || s.starts_with("import Foundation") {
        return "swift";
    }
    if s.contains("Write-Host ")
        || s.contains("Write-Output ")
        || s.contains("$env:")
        || s.starts_with("Get-")
    {
        return "powershell";
    }
    if s.starts_with("FROM ")
        && (s.contains("\nRUN ") || s.contains("\nCOPY ") || s.contains("\nCMD "))
    {
        return "dockerfile";
    }
    if first.contains(" HTTP/") || first.starts_with("HTTP/") {
        return "http";
    }
    if s.starts_with("graph ") || s.starts_with("flowchart ") || s.starts_with("sequenceDiagram") {
        return "mermaid";
    }
    if s.starts_with("---\n") && s.contains(": ") {
        return "yaml";
    }
    let sql_start = lower
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("--"))
        .unwrap_or("");
    let mut sql_words = sql_start.split_whitespace();
    if match (sql_words.next(), sql_words.next()) {
        (Some("select"), _) => sql_start.len() > 6 || lower.contains("from "),
        (Some("insert"), Some("into"))
        | (Some("delete"), Some("from"))
        | (Some("create" | "alter" | "drop"), Some("table" | "view" | "index")) => true,
        (Some("update"), _) => lower.split_whitespace().any(|w| w == "set"),
        (Some("with"), _) => lower.contains("select ") && lower.contains(" as "),
        _ => false,
    } {
        return "sql";
    }
    let mut yaml = 0;
    let mut js = false;
    let mut py = false;
    for line in s.lines().take(48).map(str::trim) {
        if line.starts_with("//") || line.starts_with("# ") || line.starts_with("-- ") {
            continue;
        }
        if line.starts_with("fn ")
            || line.starts_with("pub fn ")
            || line.starts_with("impl ")
            || line.starts_with("#[derive(")
        {
            return "rust";
        }
        if line.starts_with("def ") && line.contains(':')
            || line.starts_with("async def ")
            || line.starts_with("from ") && line.contains(" import ")
            || line.starts_with("if __name__")
        {
            return "python";
        }
        let declaration = line.strip_prefix("export ").unwrap_or(line);
        if declaration.starts_with("interface ") && declaration.contains('{')
            || declaration.starts_with("type ") && declaration.contains(" = ")
            || declaration.starts_with("enum ") && declaration.contains('{')
            || ["const ", "let ", "var ", "function ", "async function "]
                .iter()
                .any(|p| declaration.starts_with(p))
                && [": string", ": number", ": boolean", ": void", ": Promise<"]
                    .iter()
                    .any(|t| declaration.contains(t))
            || line.starts_with("import type ")
        {
            return "typescript";
        }
        if line.starts_with("echo ")
            || line
                .strip_prefix("export ")
                .and_then(|rest| rest.split_once('='))
                .is_some_and(|(key, _)| {
                    !key.is_empty() && key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                })
            || line.starts_with("set -e")
        {
            return "bash";
        }
        if line.starts_with("puts ") || line.starts_with("require '") {
            return "ruby";
        }
        if line.starts_with("local ") && (line.contains('=') || line.contains("function ")) {
            return "lua";
        }
        if line.starts_with("import ") && !line.contains(" from ") && !line.ends_with(';')
            || line.starts_with("print(")
        {
            py = true;
        }
        if declaration.starts_with("const ")
            || declaration.starts_with("let ")
            || declaration.starts_with("var ")
            || line.contains("function ") && line.contains('(')
            || line.contains("console.log(")
            || line.contains("=>")
            || line.starts_with("import ") && line.contains(" from ")
        {
            js = true;
        }
        if let Some((key, rest)) = line.split_once(':')
            && !key.is_empty()
            && key
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
            && (rest.is_empty() || rest.starts_with(' '))
        {
            yaml += 1;
        }
    }
    if js {
        return "javascript";
    }
    if py {
        return "python";
    }
    if s.starts_with("# ") || s.starts_with("## ") {
        return "markdown";
    }
    if s.contains('{') && s.contains(':') && (s.contains(';') || s.ends_with('}')) {
        return "css";
    }
    if s.starts_with('[') && first.ends_with(']') && s.contains('=') {
        return if s.contains(" = ") { "toml" } else { "ini" };
    }
    if yaml >= 2 {
        return "yaml";
    }
    ""
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::{
        buffer::{Buffer, Sel},
        inline::{Token, highlight},
        model::{Kind, Outline},
    };

    #[test]
    fn automatic_language_and_aliases_respect_explicit_plain_and_unknown_names() {
        for (expected, text) in [
            (
                "html",
                "<!DOCTYPE html>\n<html lang=\"zh-CN\">\n<title>标题</title>\n</html>",
            ),
            ("xml", "<?xml version=\"1.0\"?><book/>"),
            ("python", "from pathlib import Path\nprint(Path.cwd())"),
            ("javascript", "const hello = () => console.log('Hi');"),
            ("typescript", "interface Item { name: string }"),
            ("rust", "fn main() { println!(\"Hi\"); }"),
            ("rust", "use std::fs;\nfn main() {}"),
            ("python", "# 读取笔记\nimport json\nprint(42)"),
            ("typescript", "export const count: number = 1;"),
            ("javascript", "export let count = 1;"),
            ("html", "<!-- 片段 -->\n<h2>墨页</h2>"),
            ("xml", "<division><data/></division>"),
            (
                "java",
                "public class Test { public static void main(String[] args) {} }",
            ),
            ("csharp", "using System;\nConsole.WriteLine(1);"),
            ("cpp", "#include <iostream>\nint main() { std::cout << 2; }"),
            ("go", "package main\nfunc main() {}"),
            ("sql", "SELECT id, name FROM notes WHERE done = 1;"),
            ("sql", "-- 查询\nSELECT\n  id\nFROM notes;"),
            ("json", "{\"a\": 12, \"b\": [true, null]}"),
            ("yaml", "book: 墨页\ncount: 1"),
            ("yaml", "type: string\nrequired: true"),
            ("css", ".title { font-size: 1em; }"),
            ("bash", "#!/bin/bash\necho 'hi'"),
            ("powershell", "Write-Host 'hi'"),
            ("", "你好，墨页！"),
            ("", "x = 1"),
            ("", ""),
        ] {
            assert_eq!(detect(text), expected, "{text}");
            assert!(lookup(expected).is_some());
        }
        let src = "```TEXT\nlet x = 1;\n```\n~~~Shell\nprint(1)\n~~~\n```own-lang\nselect 1\n```";
        let outline = Outline::build(src, None);
        assert_eq!(outline.language(0, src), "text");
        assert_eq!(outline.language(1, src), "bash");
        assert_eq!(outline.language(2, src), "own-lang");
        assert_eq!(choices("h", false)[0].id, "html");
        assert_eq!(choices("js", true)[0].id, "javascript");
        assert_eq!(choices("C++", true)[0].id, "cpp");
        assert_eq!(choices("C#", true)[0].id, "csharp");
        assert!(choices("汉字", false).is_empty());
    }

    #[test]
    fn incremental_detection_and_undo_match_full_parse_without_editing_the_source() {
        let src = "```\nprint\n```\n~~~\n<html>你好</html>\n~~~";
        let mut b = Buffer::new(src.into(), None);
        assert_eq!(b.outline.language(0, &b.text), "");
        assert_eq!(b.outline.language(1, &b.text), "html");
        assert_eq!(b.rev, 0);
        let at = "```\nprint".len();
        b.edit(at..at, "('🙂')", Sel::point(at), Sel::point(at + 8), true);
        let full = Outline::build(&b.text, None);
        assert_eq!(b.outline.rows, full.rows);
        assert_eq!(b.outline.language(0, &b.text), "python");
        assert_eq!(b.outline.language(0, &b.text), full.language(0, &b.text));
        assert_eq!(b.outline.language(1, &b.text), "html");
        b.undo(false);
        assert_eq!(b.outline.language(0, &b.text), "");
        assert_eq!(b.text, src);
        let big = format!("```\n{}<!DOCTYPE html>\n```", "🙂".repeat(2000));
        let outline = Outline::build(&big, None);
        assert_eq!(outline.language(0, &big), "");
        assert_eq!(outline.rows[3].kind, Kind::Code(0));
    }

    #[test]
    fn markup_highlighting_preserves_byte_ranges_while_plain_disables_colors() {
        let src = "注 <html lang=\"zh-CN\"><h1>你好🙂</h1><!--注释--></html>";
        let at = src.find('<').unwrap();
        let pieces = highlight(src, at..src.len(), "html");
        for (text, kind) in [
            ("<html", Token::Keyword),
            ("lang", Token::Number),
            ("\"zh-CN\"", Token::String),
            ("你好🙂", Token::Plain),
            ("<!--注释-->", Token::Comment),
        ] {
            assert!(
                pieces
                    .iter()
                    .any(|p| p.text.contains(text) && p.face.token == kind)
            );
        }
        assert_eq!(
            pieces.iter().map(|p| p.text.as_str()).collect::<String>(),
            &src[at..]
        );
        for p in pieces {
            assert_eq!(p.text, src[p.range]);
        }
        assert_eq!(
            highlight(src, at..src.len(), "text")[0].face.token,
            Token::Plain
        );
    }
}
