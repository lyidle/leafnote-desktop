//! Repeatable, opt-in measurements. An explicit Markdown fixture is only
//! read as text. All writes go to the temporary workspace.
use crate::{
    markdown::buffer::{Buffer, Sel},
    storage::{
        file::{self, Start},
        index::{self, Cancel},
        search::Index,
        watch::Library,
    },
};
use anyhow::Result;
use std::{fs, hint::black_box, time::Instant};

pub fn fixture() -> String {
    let raw = if let Some(path) = std::env::var_os("LEAFNOTE_TEST_MARKDOWN") {
        fs::read_to_string(path).expect("read UTF-8 Markdown fixture")
    } else {
        include_str!("../docs/nesting.md").to_owned()
    };
    let body = raw.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    assert!(!body.trim().is_empty());
    body
}

pub fn repeat_fixture(text: &str, min: usize) -> String {
    let unit = format!("{}\n\n", text.trim_end_matches('\n'));
    unit.repeat(min.div_ceil(unit.len()))
}

#[test]
#[ignore = "creates a temporary 2,000-note library and a 32 MiB note"]
fn measure_local_operations() -> Result<()> {
    let home = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target");
    let tmp = tempfile::tempdir_in(home)?;
    let library = tmp.path().join("library");
    fs::create_dir(&library)?;
    let folder = library.as_path();
    let tokens = Cancel::default();
    for k in 0..2000 {
        let word = if k % 250 == 0 {
            "三色堇"
        } else {
            "一帧风景"
        };
        let body = format!(
            "# 观察笔记 {k} · {word}\n\n{}",
            "2026 年的第一份笔记 **风景** 与落叶，一条新观察。\n".repeat(20)
        );
        fs::write(folder.join(format!("sample-{k:04}.md")), body)?;
    }
    let (watcher, _events) = Library::open(folder)?;
    let snapshot = watcher.snapshot();
    let timer = Instant::now();
    let entries = index::scan(folder, &tokens)?;
    let scan = timer.elapsed();
    assert_eq!(entries.len(), 2000);
    let empty = Index::default();
    let timer = Instant::now();
    let mut hints = Index::rebuild(&empty, &entries, &tokens);
    hints.track(Some(snapshot));
    let idx = tmp.path().join("search.lni");
    hints.save(&idx)?;
    let index_time = timer.elapsed();
    println!(
        "file count {} · scan {scan:.2?} · index {index_time:.2?} · {} bytes",
        entries.len(),
        idx.metadata()?.len()
    );
    for (kind, word, body, hints) in [
        ("filename", "sample-125", false, &empty),
        ("stream", "三色堇", true, &empty),
        ("indexed", "三色堇", true, &hints),
    ] {
        let mut samples = vec![];
        for _ in 0..9 {
            let timer = Instant::now();
            let results = index::search(&entries, word, body, &tokens, hints);
            samples.push(timer.elapsed());
            assert_eq!(results.len(), if body { 8 } else { 10 });
        }
        samples.sort_unstable();
        println!(
            "{kind} · median {:.3?} · max {:.3?}",
            samples[4], samples[8]
        );
    }
    let file = folder.join("large.md");
    let src = repeat_fixture(&fixture(), 32 * 1024 * 1024);
    fs::write(&file, src.as_bytes())?;
    drop(src);
    let timer = Instant::now();
    let page = file::read(&file, Start::default(), None, None)?;
    let mut buffer = Buffer::new(page.text, None);
    println!(
        "long note {} bytes · first page {} bytes · read + outline {:.3?}",
        file.metadata()?.len(),
        buffer.text.len(),
        timer.elapsed()
    );
    let pos = buffer
        .outline
        .rows
        .iter()
        .find(|r| {
            r.kind == crate::markdown::model::Kind::Text && !r.body(&buffer.text).trim().is_empty()
        })
        .map_or(0, |r| r.range.end);
    let timer = Instant::now();
    for _ in 0..500 {
        buffer.edit(pos..pos, "一", Sel::point(pos), Sel::point(pos + 3), true);
        black_box(buffer.undo(false));
    }
    println!("per edit/undo {:.3?}", timer.elapsed() / 1000);
    let mut map = file::PageMap::new(&page.slice, &[]);
    let length = page.slice.stamp.len;
    let mut jump = |byte: u64| -> Result<_> {
        let timer = Instant::now();
        let (page, visited) = map.read_near(&file, || Some(byte))?;
        assert!(page.slice.start.byte <= byte && byte < page.slice.next.byte);
        let buffer = Buffer::new(page.text, Some(page.slice.start.clone()));
        black_box((buffer, visited));
        Ok(timer.elapsed())
    };
    let first = jump(length - 1)?;
    let mut known = vec![];
    for percent in [14, 96, 24, 86, 34, 76, 44, 66, 54] {
        known.push(jump(length * percent / 100)?);
    }
    known.sort_unstable();
    println!(
        "scrub · first end {first:.3?} · indexed jump {:.3?}",
        known[4]
    );
    Ok(())
}

#[test]
#[ignore = "creates a second temporary corpus with varied file sizes and content"]
fn measure_mixed_library() -> Result<()> {
    let home = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target");
    let temp = tempfile::tempdir_in(home)?;
    let folder = temp.path().join("notes");
    fs::create_dir(&folder)?;
    let mut state = 0x3a17u32;
    for k in 0..2000 {
        let mut body = format!("# 手记 {k}\n");
        if k % 250 == 0 {
            body.push_str("三色堇\n");
        }
        for n in 0..(48 + k * 277 % 1000) {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            if n % 50 == 0 {
                body.push_str(&format!("\n- **Line {n}** "));
            } else {
                body.push(char::from_u32(0x5200 + ((state >> 12) % 5000)).unwrap());
            }
        }
        fs::write(folder.join(format!("note-{k:04}.md")), body)?;
    }
    let token = Cancel::default();
    let (watcher, _events) = Library::open(&folder)?;
    let snapshot = watcher.snapshot();
    let entries = index::scan(&folder, &token)?;
    let timer = Instant::now();
    let mut hints = Index::rebuild(&Index::default(), &entries, &token);
    hints.track(Some(snapshot));
    let idx = temp.path().join("search.lni");
    hints.save(&idx)?;
    assert_eq!(hints.count(), entries.len());
    println!(
        "mixed · {} files · index {:.2?} · {} bytes",
        entries.len(),
        timer.elapsed(),
        idx.metadata()?.len()
    );
    for query in ["三色堇", "堇", "Line 100", "落叶"] {
        let expected = index::search(&entries, query, true, &token, &Index::default());
        let candidates = entries
            .iter()
            .filter(|entry| hints.candidate(entry, &query.to_lowercase()))
            .count();
        let mut times = Vec::new();
        for _ in 0..9 {
            let start = Instant::now();
            let actual = index::search(&entries, query, true, &token, &hints);
            times.push(start.elapsed());
            assert_eq!(actual, expected);
        }
        times.sort();
        println!(
            "mixed · {query} · {} hits · {candidates} candidates · median {:.3?}",
            expected.len(),
            times[4]
        );
    }
    Ok(())
}
