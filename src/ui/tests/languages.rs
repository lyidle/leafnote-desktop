use super::*;
use crate::markdown::model::Kind;

fn paste(d: &mut Desk, value: &str) {
    d.window
        .update(|_, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(value.into())));
    d.key("ctrl-v");
}

#[gpui_kit::test]
fn raw_html_paste_is_one_live_block_and_undo_returns_to_saved_note(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("welcome-create");
    d.click("mode-Live");
    let html = "<!DOCTYPE html>\n<html lang=\"zh-CN\">\n<head>\n  <meta charset=\"UTF-8\">\n  <title>标题</title>\n</head>\n<body>\n  <h1>Hello</h1>\n</body>\n</html>";
    let dirty = |d: &mut Desk| d.get(|s, cx| s.doc().unwrap().read(cx).dirty);
    paste(&mut d, &html.replace('\n', "\r\n"));
    assert_eq!(d.text(), format!("```\n{html}\n```"));
    assert_eq!(language(&mut d, 0), "html");
    d.bounds("language-0");
    assert!(dirty(&mut d));
    d.key("ctrl-z");
    assert_eq!(d.text(), "");
    assert!(!dirty(&mut d));
    d.key(if cfg!(target_os = "macos") {
        "ctrl-shift-z"
    } else {
        "ctrl-y"
    });
    assert!(dirty(&mut d));
    d.key("ctrl-s");
    assert!(!dirty(&mut d));
    d.key("ctrl-z");
    assert!(dirty(&mut d));
    d.key(if cfg!(target_os = "macos") {
        "ctrl-shift-z"
    } else {
        "ctrl-y"
    });
    assert!(!dirty(&mut d));
    d.click("language-0");
    d.click("language-item-text");
    assert_eq!(language(&mut d, 0), "text");
    d.key("ctrl-z");
    assert!(!dirty(&mut d));
}

#[gpui_kit::test]
fn paste_does_not_wrap_source_mode_prose_or_an_existing_block(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("welcome-create");
    let code = "const x = 1;\nconsole.log(x);";
    d.click("mode-Edit");
    paste(&mut d, code);
    assert_eq!(d.text(), code);
    d.key("ctrl-z");
    d.click("mode-Live");
    for text in [
        "# 标题\n正文",
        "一段说明\nconst x = 1;",
        "```js\nconst x = 1;\n```",
        "说明\n<div>标题</div>",
    ] {
        paste(&mut d, text);
        assert_eq!(d.text(), text);
        d.key("ctrl-z");
    }
    d.write("段落");
    paste(&mut d, code);
    assert_eq!(d.text(), format!("段落{code}"));
    d.key("ctrl-z");
    d.write("\n");
    paste(&mut d, code);
    assert_eq!(language(&mut d, 1), "javascript");
    d.key("ctrl-a");
    paste(&mut d, code);
    assert_eq!(d.text(), format!("段落\n```\n{code}\n```"));
}

fn language(d: &mut Desk, row: usize) -> String {
    d.get(|s, cx| {
        let data = s.doc().unwrap().read(cx).data.as_ref().unwrap();
        let Kind::OpenFence(id) = data.outline.rows[row].kind else {
            panic!("expected opening fence")
        };
        data.outline.language(id, &data.text).into()
    })
}

#[gpui_kit::test]
fn suggestions_complete_a_fence_and_respect_cancel_undo_and_existing_body(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("welcome-create");
    d.click("mode-Live");
    d.write("开头🙂\n```");
    assert!(d.position("code-languages").is_none());
    d.write("h");
    assert!(d.position("language-item-html").is_some());
    d.key("escape");
    assert_eq!(d.text(), "开头🙂\n```h");
    assert!(d.position("code-languages").is_none());
    d.write("t");
    d.key("enter");
    assert_eq!(d.text(), "开头🙂\n```html\n\n```");
    d.key("ctrl-z");
    assert_eq!(d.text(), "开头🙂\n```ht");
    d.key(if cfg!(target_os = "macos") {
        "ctrl-shift-z"
    } else {
        "ctrl-y"
    });
    assert_eq!(language(&mut d, 1), "html");
    d.write("<h1>世界</h1>");
    assert_eq!(d.text(), "开头🙂\n```html\n<h1>世界</h1>\n```");
    d.key("ctrl-home down end backspace backspace");
    d.key("enter");
    assert_eq!(d.text(), "开头🙂\n```html\n<h1>世界</h1>\n```");
    d.key("ctrl-end right");
    d.write("\n~~~");
    d.write("pyth");
    d.key("tab");
    assert!(d.text().ends_with("~~~python"));
    d.key("enter");
    assert!(d.text().ends_with("~~~python\n\n~~~"));
}

#[gpui_kit::test]
fn suggestions_flip_around_the_caret_and_accept_mouse_or_alias(cx: &mut TestAppContext) {
    let mut d = Desk::sized(cx, false, 960., 560.);
    d.click("welcome-create");
    d.click("mode-Live");
    d.write("```h");
    let top = d.bounds("language-0");
    assert!(d.bounds("code-languages").top() > top.bottom());
    d.click("language-item-html");
    assert_eq!(d.text(), "```html");
    assert!(d.position("code-languages").is_none());
    d.key("enter");
    d.write("<main>墨页</main>");
    d.key("ctrl-end");
    d.write(&format!("{}```", "\n".repeat(24)));
    d.write("js");
    let header = d.bounds("language-26");
    let choices = d.bounds("code-languages");
    assert!(choices.bottom() < header.top(), "{choices:?} vs {header:?}");
    d.key("enter");
    assert!(d.text().ends_with("```js\n\n```"));
    d.write("const n = 1;");
    assert_eq!(language(&mut d, 26), "javascript");
    d.click("language-26");
    let header = d.bounds("language-26");
    assert!(d.bounds("code-languages").bottom() < header.top());
    d.click("language-26");
    assert!(d.position("language-filter").is_none());
    assert!(d.position("code-languages").is_none());
    d.key("a");
    assert!(d.text().ends_with("const n = 1;a\n```"));
}

#[gpui_kit::test]
fn manual_language_search_changes_one_word_in_both_windows_and_can_be_cleared(
    cx: &mut TestAppContext,
) {
    let mut d = Desk::new(cx, false);
    d.click("welcome-create");
    d.click("mode-Live");
    let text =
        "开场😊\n  ~~~~  \n<!DOCTYPE html>\n<h1>中文</h1>\n  ~~~~\n```py title=测试\nprint(1)\n```";
    d.write(text);
    assert_eq!(language(&mut d, 1), "html");
    assert_eq!(language(&mut d, 5), "python");
    let mut sticky = d.float_current(cx);
    sticky.click("mode-Live");
    d.window.update(|w, _| w.activate_window());
    d.draw();
    d.click("language-1");
    assert!(d.position("language-search").is_none());
    assert!(d.bounds("language-filter").bottom() <= d.bounds("code-languages").top());
    d.key("t s");
    assert!(d.position("language-item-typescript").is_some());
    d.key("enter");
    let changed = text.replacen("~~~~  \n", "~~~~  typescript\n", 1);
    assert_eq!(d.text(), changed);
    assert_eq!(sticky.text(), changed);
    d.key("ctrl-z");
    assert_eq!(d.text(), text);
    d.click("language-5");
    d.click("language-item-text");
    assert_eq!(d.text(), text.replace("py title", "text title"));
    d.click("language-5");
    d.click("language-item-auto");
    assert_eq!(d.text(), text.replace("py title", "auto title"));
    assert_eq!(language(&mut d, 5), "python");
    d.click("language-1");
    d.key("escape");
    assert!(d.position("language-filter").is_none());
    d.click("mode-Preview");
    assert!(d.position("language-1").is_some());
    d.click("language-1");
    assert!(d.position("language-filter").is_none());
    d.click("mode-Edit");
    assert!(d.position("language-1").is_none());
    assert_eq!(d.text(), text.replace("py title", "auto title"));
}

#[gpui_kit::test]
fn opening_or_filtering_the_language_menu_respects_the_current_alias_and_ime(
    cx: &mut TestAppContext,
) {
    let mut d = Desk::new(cx, false);
    d.click("welcome-create");
    d.click("mode-Live");
    let original = "```rs title=示例\nfn main() {}\n```";
    d.write(original);
    d.click("language-0");
    d.bounds("language-item-rust");
    d.bounds("language-item-auto");
    d.key("enter");
    assert_eq!(d.text(), original);
    d.click("language-0");
    d.key("h backspace enter");
    assert_eq!(d.text(), original);
    d.click("language-0");
    d.act(|s, w, cx| {
        let editor = &s.current().unwrap().editor;
        let field = editor.read(cx).language_search().unwrap();
        field.update(cx, |f, cx| {
            f.replace_and_mark_text_in_range(None, "h", None, w, cx)
        });
        assert!(field.read(cx).is_composing());
        editor.update(cx, |e, cx| {
            assert!(!e.language_key(&gpui_kit::Keystroke::parse("enter").unwrap(), w, cx));
        });
        field.update(cx, |f, cx| f.replace_text_in_range(None, "汉", w, cx));
    });
    d.bounds("language-filter");
    d.key("escape");
    assert_eq!(d.text(), original);
}

#[gpui_kit::test]
fn editing_the_same_note_dismisses_a_stale_language_choice(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("welcome-create");
    d.click("mode-Live");
    d.write("```\nselect 1;\n```");
    let mut sticky = d.float_current(cx);
    sticky.click("mode-Live");
    sticky.click("language-0");
    assert!(sticky.position("language-filter").is_some());
    d.write("\n其他");
    sticky.draw();
    assert!(sticky.position("language-filter").is_none());
    assert_eq!(sticky.text(), "```\nselect 1;\n```\n其他");
}
