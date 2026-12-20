//! Debug-only offscreen sample. Nothing runs on the release startup path.
use super::*;

pub(super) fn sample(case: &str, notes: &Path) -> Result<Vec<PathBuf>> {
    match case {
        "welcome" | "sticky" => Ok(Vec::new()),
        "long" => {
            use std::io::Write;
            let note = notes.join("long.md");
            let mut stream = std::io::BufWriter::new(fs::File::create_new(&note)?);
            let body = include_str!("../../../docs/nesting.md").replace("\r\n", "\n");
            let block = format!("{}\n\n", body.trim_end_matches('\n'));
            for _ in 0..(32 * 1024 * 1024usize).div_ceil(block.len()) {
                stream.write_all(block.as_bytes())?;
            }
            stream.flush()?;
            Ok(vec![note])
        }
        "tabs" => (1..=36)
            .map(|n| {
                let note = notes.join(format!("entry-{n}.md"));
                fs::write(
                    &note,
                    format!("# 记录 {n}\r\n正文和 *笔记*\r\n").repeat(1800),
                )?;
                Ok(note)
            })
            .collect(),
        "pictures" => {
            let mut text = String::from("图文便签\n");
            for n in 0..6 {
                let name = format!("sample-{n}.svg");
                let color = 0x2769a3 + n * 0x020100;
                fs::write(
                    notes.join(&name),
                    format!(
                        r##"<svg xmlns="http://www.w3.org/2000/svg" width="960" height="960"><rect width="960" height="960" fill="#{color:06x}"/></svg>"##
                    ),
                )?;
                text.push_str(&format!("![图{n}]({name}) "));
            }
            let note = notes.join("pictures.md");
            fs::write(&note, text)?;
            Ok(vec![note])
        }
        _ => anyhow::bail!("Unknown idle sample"),
    }
}

pub(super) fn capture(w: &mut Window, cx: &mut Cx) {
    cx.spawn_in(w, async move |_, cx| {
        // Allow asynchronous file reads and image uploads to complete.
        for n in 0..4 {
            cx.background_executor()
                .timer(Duration::from_millis(600))
                .await;
            cx.update(|w, cx| {
                assert!(!w.is_visible());
                if n == 0 {
                    w.bounds_changed(cx);
                }
                w.draw(cx).clear(cx);
                if n == 3 {
                    w.render_to_image()
                        .unwrap()
                        .save(dest().join("idle.png"))
                        .unwrap();
                }
            })
            .unwrap();
        }
        eprintln!("LEAFNOTE_IDLE_READY");
        cx.background_executor()
            .timer(Duration::from_secs(16))
            .await;
        let _ = cx.update(|_, cx| cx.quit());
    })
    .detach();
}
