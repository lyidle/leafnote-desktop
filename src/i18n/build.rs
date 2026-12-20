//! Locale catalogs are build inputs only. Both launchers link a much smaller
//! table for failures that happen before the full application can run.
use std::{collections::BTreeMap, fmt::Write, fs, path::Path};

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        out.push(if c == '\\' {
            match chars.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('r') => '\r',
                Some('\\') => '\\',
                _ => panic!("invalid escape in {s}"),
            }
        } else {
            c
        });
    }
    out
}

fn placeholders(text: &str) -> Vec<usize> {
    let mut fields = vec![];
    for chunk in text.split('{').skip(1) {
        let (slot, _) = chunk.split_once('}').expect("unclosed translation slot");
        fields.push(slot.parse::<usize>().expect("expected a numbered slot"));
    }
    assert_eq!(
        fields.len(),
        text.matches('}').count(),
        "extra brace in {text}"
    );
    fields.sort_unstable();
    fields
}

pub fn generate(out: &Path) {
    let dir = Path::new("locales");
    println!("cargo:rerun-if-changed=locales");
    let meta = fs::read_to_string(dir.join("languages.tsv")).unwrap();
    let mut variants = vec![];
    let mut names = vec![];
    let mut tags = vec![];
    for row in meta.lines().skip(1) {
        let mut columns = row.split('\t');
        let [variant, tag, name] = std::array::from_fn(|_| columns.next().unwrap());
        assert!(columns.next().is_none() && !name.is_empty() && !tag.is_empty());
        assert!(!tags.contains(&tag) && !variants.contains(&variant));
        variants.push(variant);
        names.push(name);
        tags.push(tag);
    }
    assert_eq!(tags.first(), Some(&"zh-CN"));
    let n = tags.len();
    assert!(n < 255);
    let all = variants
        .iter()
        .map(|v| format!("Self::{v}"))
        .collect::<Vec<_>>()
        .join(",");
    let enum_def = format!(
        "#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]\n\
        #[repr(u8)] pub enum Language {{ #[default] System, {} }}\n\
        impl Language {{ pub const ALL: [Self; {}] = [Self::System, {}]; }}\n\
        const NAMES: [&str; {n}] = {names:?};\n",
        variants.join(","),
        n + 1,
        all,
    );
    fs::write(out.join("languages.rs"), enum_def).unwrap();

    let mut paths = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    paths.sort();
    let mut rows = BTreeMap::new();
    let mut bootstrap = BTreeMap::new();
    for path in paths {
        if !path.extension().is_some_and(|e| e == "tsv") || path.ends_with("languages.tsv") {
            continue;
        }
        let s = fs::read_to_string(&path).unwrap();
        let mut lines = s.lines();
        assert_eq!(
            lines.next().unwrap(),
            tags.join("\t"),
            "bad header in {path:?}"
        );
        for (i, line) in lines.enumerate() {
            let loc = format!("{}:{}", path.display(), i + 2);
            let values: Vec<_> = line.split('\t').map(unescape).collect();
            assert_eq!(values.len(), n, "translation columns at {loc}");
            assert!(
                values.iter().all(|s| !s.trim().is_empty()),
                "missing translation at {loc}"
            );
            let key = values[0].clone();
            let slots = placeholders(&key);
            assert!(
                slots.iter().copied().eq(0..slots.len()),
                "number slots from 0 at {loc}"
            );
            for text in &values[1..] {
                assert_eq!(slots, placeholders(text), "different slots at {loc}");
            }
            if path.ends_with("launcher.tsv") {
                bootstrap.insert(key.clone(), values.clone());
            }
            assert!(
                rows.insert(key, values).is_none(),
                "duplicate translation at {loc}"
            );
        }
    }
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        windows_versions(out, &tags, &rows["墨页"]);
    }
    // Rust str ordering is also the binary search order at runtime.
    for (file, rows) in [("catalog.rs", rows), ("launch_catalog.rs", bootstrap)] {
        assert!(!rows.is_empty(), "empty {file}");
        let mut source =
            format!("const TAGS: [&str; {n}] = {tags:?};\nstatic MESSAGES: &[[&str; {n}]] = &[\n");
        for row in rows.values() {
            writeln!(source, "{row:?},").unwrap();
        }
        source.push_str("];\n");
        fs::write(out.join(file), source).unwrap();
    }
}

// VersionInfo controls the application name shown by Explorer. A single icon
// is shared by every language. Program names and registration IDs stay stable.
#[cfg(windows)]
fn windows_versions(out: &Path, tags: &[&str], names: &[String]) {
    use windows_sys::Win32::Globalization::LocaleNameToLCID;
    let icon = out
        .join("LeafNote.ico")
        .to_string_lossy()
        .replace('\\', "\\\\");
    let mut rc = format!("#pragma code_page(65001)\nLANGUAGE 0, 0\n1 ICON \"{icon}\"\n");
    let version = out.join("leafnote-version.rc");
    let mut seen = std::collections::BTreeSet::new();
    for (tag, name) in tags.iter().zip(names) {
        let wide: Vec<_> = tag.encode_utf16().chain([0]).collect();
        // Zero flags resolves neutral names such as "en" and "ja" to an LCID.
        let id = unsafe { LocaleNameToLCID(wide.as_ptr(), 0) } as u16;
        assert!(
            id != 0 && seen.insert(id),
            "invalid or repeated Windows locale: {tag}"
        );
        writeln!(rc, "LANGUAGE {}, {}", id & 0x3ff, id >> 10).unwrap();
        winresource::WindowsResource::new()
            .set_language(id)
            .set("ProductName", name)
            .set("FileDescription", name)
            .set("CompanyName", "LeafNote")
            .write_resource_file(&version)
            .unwrap();
        rc.push_str(&fs::read_to_string(&version).unwrap());
    }
    fs::write(out.join("leafnote.rc"), rc).unwrap();
}
