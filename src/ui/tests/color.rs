use super::*;
use gpui_kit::{ClipboardItem, MouseButton, ScrollDelta, ScrollEvent, point};

fn reveal_row(d: &mut Desk, id: &'static str) {
    let y = d.bounds(id).center().y;
    d.window.simulate_event(ScrollEvent {
        position: point(px(480.), px(420.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(350.) - y)),
        ..Default::default()
    });
    d.draw();
}

fn scroll_end(d: &mut Desk) {
    d.window.simulate_event(ScrollEvent {
        position: point(px(480.), px(420.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-3000.))),
        ..Default::default()
    });
    d.draw();
}

fn syntax(cx: &mut TestAppContext) -> Desk {
    let mut d = Desk::new(cx, false);
    d.click("settings");
    d.click("prefs-Code");
    d.click("sync");
    d.click("edit-dark-false");
    scroll_end(&mut d);
    d
}

fn keyword(d: &mut Desk) -> u32 {
    d.get(|s, cx| {
        let p = &s.book.read(cx).config.profiles[0];
        p.syntax[0].code(p.colors.ink(false)).keyword
    })
}

fn replace(d: &mut Desk, id: &'static str, value: &str) {
    d.click(id);
    d.window
        .update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(value.to_string())));
    d.key("ctrl-a ctrl-v");
}

#[gpui_kit::test]
fn picker_tracks_the_pointer_outside_and_escape_only_closes_the_panel(cx: &mut TestAppContext) {
    let mut d = syntax(cx);
    let previous = d.get(|s, cx| s.book.read(cx).config.profiles.clone());
    assert!(d.position("color-plane").is_none());
    let trigger = d.bounds("color-Keyword");
    d.click("color-Keyword");
    let plane = d.bounds("color-plane");
    let hue = d.bounds("color-hue");
    assert!(
        plane.top() > px(12.) && (hue.bottom() < trigger.top() || plane.top() > trigger.bottom())
    );
    assert!(plane.size.width >= px(225.) && plane.size.height >= px(144.));
    d.window
        .simulate_mouse_down(hue.center(), MouseButton::Left, Default::default());
    d.draw();
    let cyan = keyword(&mut d);
    assert_eq!((cyan >> 8) & 255, cyan & 255);
    let right = point(hue.right() + px(60.), hue.bottom() + px(35.));
    d.window
        .simulate_mouse_move(right, MouseButton::Left, Default::default());
    d.draw();
    let red = keyword(&mut d);
    assert_eq!(red & 255, (red >> 8) & 255);
    assert_ne!(red, cyan);
    d.window
        .simulate_mouse_up(right, MouseButton::Left, Default::default());
    d.draw();
    d.window
        .simulate_mouse_down(plane.center(), MouseButton::Left, Default::default());
    d.draw();
    assert_eq!(keyword(&mut d), 0x804040);
    let top = point(plane.right() + px(3.), plane.top() - px(15.));
    d.window
        .simulate_mouse_move(top, MouseButton::Left, Default::default());
    d.draw();
    assert_eq!(keyword(&mut d), 0xff0000);
    d.window
        .simulate_mouse_up(top, MouseButton::Left, Default::default());
    d.draw();
    d.key("escape");
    assert!(d.position("color-plane").is_none());
    d.bounds("leave-settings");
    let updated = d.get(|s, cx| s.book.read(cx).config.profiles.clone());
    assert_eq!(previous[1], updated[1]);
    assert_eq!(previous[0].syntax[1], updated[0].syntax[1]);
    reveal_row(&mut d, "code-0");
    d.click("code-0");
    assert_eq!(keyword(&mut d), previous[0].colors.ink(false).code.keyword);
}

#[gpui_kit::test]
fn picker_edits_three_opaque_formats_without_losing_precision(cx: &mut TestAppContext) {
    let mut d = syntax(cx);
    d.click("color-Keyword");
    replace(&mut d, "color-value-0", "#1677FF");
    assert_eq!(keyword(&mut d), 0x1677ff);
    replace(&mut d, "color-value-0", "#FF00AA80");
    assert_eq!(keyword(&mut d), 0x1677ff);
    replace(&mut d, "color-value-0", "a13bc4");
    assert_eq!(keyword(&mut d), 0xa13bc4);
    d.click("color-format");
    d.click("color-HSB");
    d.bounds("color-value-2");
    assert_eq!(keyword(&mut d), 0xa13bc4);
    d.click("color-format");
    d.click("color-RGB");
    assert_eq!(keyword(&mut d), 0xa13bc4);
    replace(&mut d, "color-value-1", "255");
    assert_eq!(keyword(&mut d), 0xa1ffc4);
    replace(&mut d, "color-value-2", "256");
    assert_eq!(keyword(&mut d), 0xa1ffc4);
    d.click("color-format");
    d.key("escape");
    assert!(d.position("color-HSB").is_none());
    d.bounds("color-plane");
    d.click("color-format");
    d.click("color-HSB");
    replace(&mut d, "color-value-2", "0");
    assert_eq!(keyword(&mut d), 0);
    replace(&mut d, "color-value-0", "240");
    replace(&mut d, "color-value-1", "100");
    replace(&mut d, "color-value-2", "100");
    assert_eq!(keyword(&mut d), 0x0000ff);
    d.key("enter");
    assert!(d.position("color-plane").is_none());
    d.bounds("leave-settings");
}

#[gpui_kit::test]
fn picker_keeps_code_inline_callouts_and_window_targets_separate(cx: &mut TestAppContext) {
    let mut d = Desk::sized(cx, false, 800., 544.);
    d.click("settings");
    d.click("prefs-Code");
    d.click("sync");
    d.click("target-1");
    d.click("edit-dark-true");
    let before = d.get(|s, cx| s.book.read(cx).config.profiles.clone());
    reveal_row(&mut d, "color-Keyword");
    d.click("color-Keyword");
    replace(&mut d, "color-value-0", "#012345");
    d.key("escape");
    reveal_row(&mut d, "color-InlineBg");
    d.click("color-InlineBg");
    replace(&mut d, "color-value-0", "#112233");
    d.click("prefs-Callouts");
    assert!(d.position("color-plane").is_none());
    reveal_row(&mut d, "color-Callout(0, true)");
    d.click("color-Callout(0, true)");
    replace(&mut d, "color-value-0", "#556677");
    d.click("prefs-Theme");
    let after = d.get(|s, cx| s.book.read(cx).config.profiles.clone());
    let mut expected = before;
    let ink = expected[1].colors.ink(true);
    let syntax = &mut expected[1].syntax[1];
    let mut code = syntax.code(ink);
    code.keyword = 0x012345;
    syntax.code = Some(code);
    let mut inline = syntax.inline(ink);
    inline.bg = 0x112233;
    syntax.inline = Some(inline);
    expected[1].callouts[0].colors[1].bg = 0x556677;
    assert_eq!(after, expected);
}

#[gpui_kit::test]
fn rapid_pick_and_release_does_not_leave_a_drag_behind(cx: &mut TestAppContext) {
    let mut d = syntax(cx);
    d.click("color-Keyword");
    let plane = d.bounds("color-plane");
    d.window
        .simulate_mouse_down(plane.center(), MouseButton::Left, Default::default());
    let end = point(plane.left(), plane.top());
    d.window
        .simulate_mouse_up(end, MouseButton::Left, Default::default());
    d.draw();
    assert_eq!(keyword(&mut d), 0xffffff);
    d.click("color-format");
    assert_eq!(keyword(&mut d), 0xffffff);
    d.click("color-HSB");
    replace(&mut d, "color-value-0", "360");
    replace(&mut d, "color-value-1", "100");
    assert_eq!(keyword(&mut d), 0xff0000);
    d.click("color-copy");
    let copied = d
        .window
        .update(|_, cx| cx.read_from_clipboard().and_then(|x| x.text()));
    assert_eq!(copied.as_deref(), Some("#FF0000"));
}

use crate::domain::{
    appearance::{Ink, Mode, Profile},
    presets::{Library, PRESETS, Scheme},
    settings::Settings,
};

fn palettes(cx: &mut TestAppContext) -> Desk {
    let mut d = Desk::new(cx, false);
    d.click("settings");
    d.click("prefs-Theme");
    d.click("sync");
    d.click("mode-Light");
    d
}

fn profiles(d: &mut Desk) -> [Profile; 2] {
    d.get(|s, cx| s.book.read(cx).config.profiles.clone())
}

fn visible(d: &mut Desk) -> (Ink, bool) {
    d.window.update(|w, cx| d.view.read(cx).ink(w, cx))
}

fn copied(d: &mut Desk) -> String {
    d.click("copy-color");
    d.window
        .update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap())
}

#[gpui_kit::test]
fn seed_draft_previews_only_here_and_cancel_never_persists(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("welcome-create");
    d.write("正文 **不应改变**\n\n`inline`\n\n> [!TIP] 文字");
    let original = d.text();
    let mut sticky = d.float_current(cx);
    d.click("settings");
    d.click("prefs-Theme");
    d.click("mode-Light");
    let stored = profiles(&mut d);
    let saved = visible(&mut d);
    d.click("swatch-0");
    assert!(d.position("scheme-name").is_none());
    d.click("color-hue");
    d.click("tone2");
    d.click("reverse-hue");
    d.click("contrast1");
    assert_ne!(visible(&mut d), saved);
    d.key("ctrl-shift-l");
    assert!(visible(&mut d).1);
    sticky.draw();
    assert_eq!(visible(&mut sticky), saved);
    assert_eq!(profiles(&mut d), stored);
    d.act(|s, _, cx| s.book.update(cx, |b, cx| b.persist(cx)));
    let settings = d.get(|s, cx| s.book.read(cx).store.root.join("settings.json"));
    let disk: Settings = serde_json::from_slice(&fs::read(settings).unwrap()).unwrap();
    assert_eq!(disk.profiles, stored);
    d.click("cancel-look");
    assert_eq!(visible(&mut d), saved);
    d.click("new-color");
    d.click("mode-Dark");
    d.click("color-plane");
    d.key("escape");
    assert!(d.position("color-plane").is_none());
    d.bounds("swatch-0");
    assert_eq!(visible(&mut d), saved);
    d.click("new-color");
    d.click("mode-Dark");
    d.click("prefs-Space");
    assert_eq!(visible(&mut d), saved);
    d.click("leave-settings");
    assert_eq!(profiles(&mut d), stored);
    assert_eq!(d.text(), original);
    assert_eq!(sticky.text(), original);
}

#[gpui_kit::test]
fn linked_colors_can_use_different_modes_after_editing_a_sticky(cx: &mut TestAppContext) {
    let mut d = palettes(cx);
    d.click("sync-mode");
    d.click("target-1");
    d.click("sync");
    d.click("confirm");
    d.click("new-color");
    d.click("mode-Dark");
    d.click("color-hue");
    let preview = visible(&mut d);
    d.click("save-look");
    let [main, sticky] = profiles(&mut d);
    assert_eq!(main.mode, Mode::Light);
    assert_eq!(sticky.mode, Mode::Dark);
    assert_eq!(main.colors, sticky.colors);
    assert_eq!(preview, (sticky.colors.ink(true), true));
    assert_eq!(visible(&mut d), (main.colors.ink(false), false));
}

#[gpui_kit::test]
fn presets_filter_select_edit_and_restore_both_modes(cx: &mut TestAppContext) {
    let mut d = palettes(cx);
    for (tab, swatch, idx) in [
        ("group-2", "swatch-7", 7),
        ("group-3", "swatch-13", 13),
        ("group-1", "swatch-2", 2),
    ] {
        d.click(tab);
        d.click(swatch);
        let saved = profiles(&mut d);
        assert_eq!(saved[0].colors.active(), PRESETS[idx].scheme());
        assert_eq!(saved[1].colors, Library::default());
        assert_eq!(saved[0].mode, Mode::Light);
    }
    assert!(d.position("color-action-2-2").is_none());
    d.click("swatch-2");
    replace(&mut d, "scheme-value-0", "093A42");
    d.click("mode-Dark");
    d.click("tone1");
    d.click("reverse-hue");
    d.click("contrast-1");
    let preview = visible(&mut d);
    d.click("save-look");
    assert_eq!(visible(&mut d), preview);
    let edited = profiles(&mut d);
    let selected = edited[0].colors.active();
    assert_eq!(selected.color, 0x093a42);
    assert_eq!(selected.tune.tone, 1);
    assert!(selected.tune.flip);
    assert_eq!(selected.tune.contrast, -5);
    assert_eq!(edited[1].mode, Mode::Dark);
    assert_eq!(edited[1].colors, Library::default());
    d.click("mode-Light");
    assert_eq!(visible(&mut d).0, selected.ink(false));
    d.click("color-action-2-0");
    d.click("reset-look");
    assert_eq!(visible(&mut d).0, Ink::from(PRESETS[2], false));
    d.click("cancel-look");
    assert_eq!(visible(&mut d).0, selected.ink(false));
    d.click("swatch-2");
    d.click("reset-look");
    d.click("save-look");
    assert_eq!(profiles(&mut d)[0].colors.active(), PRESETS[2].scheme());
}

#[gpui_kit::test]
fn custom_palette_edit_rename_remove_and_reopen(cx: &mut TestAppContext) {
    let mut d = palettes(cx);
    d.click("group-4");
    d.click("custom-empty");
    replace(&mut d, "scheme-name", "山茶");
    replace(&mut d, "scheme-value-0", "#FFEEAB");
    d.click("mode-Dark");
    d.click("save-look");
    let saved = profiles(&mut d);
    assert_eq!(saved[0].colors.active().name, "山茶");
    assert_eq!(saved[0].colors.active().color, 0xffeeab);
    d.act(|s, _, cx| s.book.update(cx, |b, cx| b.persist(cx)));
    let settings = d.get(|s, cx| s.book.read(cx).store.root.join("settings.json"));
    let disk: Settings = serde_json::from_slice(&fs::read(settings).unwrap()).unwrap();
    assert_eq!(disk.profiles, saved);
    d.click("swatch-17");
    replace(&mut d, "scheme-name", "默认");
    d.click("save-look");
    assert_eq!(profiles(&mut d), saved);
    d.bounds("scheme-name");
    d.click("reset-look");
    replace(&mut d, "scheme-name", "茶花");
    d.click("save-look");
    let renamed = profiles(&mut d);
    assert!(renamed[0].colors.get("山茶").is_none());
    assert_eq!(renamed[0].colors.active().name, "茶花");
    d.click("color-action-17-2");
    d.click("cancel");
    assert_eq!(profiles(&mut d), renamed);
    d.click("color-action-17-2");
    d.click("confirm");
    assert_eq!(profiles(&mut d)[0].colors, Library::default());
    d.bounds("custom-empty");
}

#[gpui_kit::test]
fn draft_validates_each_channel_keeps_precision_and_copies_all_formats(cx: &mut TestAppContext) {
    let mut d = palettes(cx);
    d.click("new-color");
    let before = profiles(&mut d);
    replace(&mut d, "scheme-value-0", "#1677FF");
    assert_eq!(copied(&mut d), "#1677FF");
    replace(&mut d, "scheme-value-0", "#1677FF50");
    d.click("save-look");
    assert_eq!(profiles(&mut d), before);
    replace(&mut d, "scheme-value-0", "#a13bc4");
    d.click("fmt-1");
    d.click("fmt-2");
    assert_eq!(copied(&mut d), "rgb(161, 59, 196)");
    replace(&mut d, "scheme-value-0", "256");
    replace(&mut d, "scheme-value-1", "18");
    d.click("save-look");
    assert_eq!(profiles(&mut d), before);
    replace(&mut d, "scheme-value-0", "0");
    assert_eq!(copied(&mut d), "rgb(0, 18, 196)");
    d.click("fmt-1");
    replace(&mut d, "scheme-value-0", "240°");
    replace(&mut d, "scheme-value-1", "100%");
    replace(&mut d, "scheme-value-2", "100%");
    assert_eq!(copied(&mut d), "hsb(240, 100%, 100%)");
    d.click("save-look");
    let active = profiles(&mut d)[0].colors.active();
    assert_eq!(active.color, 0x0000ff);
    assert_eq!(active.tune.format, 1);
}

#[gpui_kit::test]
fn compact_draft_handles_drag_release_and_extreme_contrast(cx: &mut TestAppContext) {
    let mut d = Desk::sized(cx, false, 800., 544.);
    d.click("settings");
    d.click("prefs-Theme");
    for control in [
        "import-color",
        "export-colors",
        "new-color",
        "group-4",
        "sync-mode",
        "mode-System",
        "swatch-0",
    ] {
        let rect = d.bounds(control);
        assert!(
            rect.left() >= px(181.) && rect.right() <= px(800.) && rect.bottom() <= px(544.),
            "{control}: {rect:?}"
        );
    }
    d.click("new-color");
    for control in [
        "scheme-name",
        "reset-look",
        "cancel-look",
        "save-look",
        "color-plane",
        "mode-Dark",
        "tone3",
        "color-contrast",
        "preview-color-4",
        "scheme-value-0",
    ] {
        let rect = d.bounds(control);
        assert!(
            rect.left() >= px(181.) && rect.right() <= px(800.) && rect.bottom() <= px(544.),
            "{control}: {rect:?}"
        );
    }
    let hue = d.bounds("color-hue");
    d.window
        .simulate_mouse_down(hue.center(), MouseButton::Left, Default::default());
    d.window.simulate_mouse_up(
        point(hue.right() + px(12.), hue.top()),
        MouseButton::Left,
        Default::default(),
    );
    d.draw();
    let plane = d.bounds("color-plane");
    d.window
        .simulate_mouse_down(plane.center(), MouseButton::Left, Default::default());
    d.window.simulate_mouse_up(
        point(plane.right() + px(10.), plane.top() - px(5.)),
        MouseButton::Left,
        Default::default(),
    );
    d.draw();
    scroll_end(&mut d);
    let slider = d.bounds("color-contrast");
    assert!(slider.bottom() <= px(544.));
    d.window
        .simulate_mouse_down(slider.center(), MouseButton::Left, Default::default());
    d.window.simulate_mouse_move(
        point(slider.right() + px(100.), slider.top()),
        MouseButton::Left,
        Default::default(),
    );
    d.draw();
    d.window.simulate_mouse_up(
        point(slider.right() + px(100.), slider.top()),
        MouseButton::Left,
        Default::default(),
    );
    d.draw();
    d.click("contrast1");
    d.click("save-look");
    let active = profiles(&mut d)[0].colors.active();
    assert_eq!(active.tune.contrast, 100);
    assert_eq!(active.color, 0xff0000);
}

#[gpui_kit::test]
fn multiple_imports_commit_atomically_and_do_not_switch_the_active_scheme(cx: &mut TestAppContext) {
    let mut d = palettes(cx);
    let before = profiles(&mut d);
    let root = d._tmp.path();
    let good = root.join("garden.json");
    let bad = root.join("bad.json");
    let mut exported = Library::default();
    let color = Scheme {
        name: "竹".into(),
        color: 0x559977,
        tune: Default::default(),
    };
    exported.save("", color.clone()).unwrap();
    exported.export(None, &good).unwrap();
    fs::write(&bad, b"{}").unwrap();
    d.act(|s, _, cx| s.merge_colors(0, vec![good.clone(), bad], cx));
    assert_eq!(profiles(&mut d), before);
    d.act(|s, _, cx| s.merge_colors(0, vec![good.clone(), good], cx));
    let after = profiles(&mut d);
    assert_eq!(after[0].colors.active(), before[0].colors.active());
    assert_eq!(after[0].colors.items().len(), 18);
    assert_eq!(after[0].colors.get("竹"), Some(color));
    assert_eq!(after[1], before[1]);
    d.bounds("swatch-17");
}

#[gpui_kit::test]
fn required_style_fields_report_errors_below_inputs(cx: &mut TestAppContext) {
    let mut d = Desk::sized(cx, false, 1050., 850.);
    d.click("settings");
    d.click("prefs-Callouts");
    d.click("add-callout");
    d.bounds("callout-key-error");
    d.bounds("callout-name-error");
    d.key("t o d o");
    assert!(d.position("callout-key-error").is_none());
    d.bounds("callout-name-error");
    d.click("prefs-Code");
    reveal_row(&mut d, "save-code");
    d.click("save-code");
    d.bounds("code-name-error");
}
