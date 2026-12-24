use super::*;
use crate::ui::{decision, lifecycle};

fn register(desk: &mut Desk) -> Entity<Session> {
    let book = desk.get(|r, _| r.book.clone());
    desk.act(|room, w, cx| {
        let entry = (cx.weak_entity(), w.window_handle());
        book.update(cx, |s, _| {
            if room.sticky {
                s.stickies.push(entry);
            } else {
                s.main = Some(entry);
            }
        });
    });
    book
}

fn tray_quit(book: &Entity<Session>, cx: &mut TestAppContext) {
    cx.update(|cx| lifecycle::tray_action(book, lifecycle::Action::Exit, cx));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn tray_collects_shared_notes_once_and_waits_for_all_saves(cx: &mut TestAppContext) {
    let mut main = Desk::new(cx, false);
    let book = register(&mut main);
    main.key("ctrl-n");
    main.write("Shared");
    let a = main.get(|s, _| s.current_path().unwrap());
    let mut floating = main.float_current(cx);
    register(&mut floating);
    main.key("ctrl-n");
    main.write("Second");
    let b = main.get(|s, _| s.current_path().unwrap());
    assert_ne!(a, b);
    tray_quit(&book, cx);
    let first = cx.update(|cx| decision::current(cx));
    assert_eq!(cx.update(|cx| cx.windows().len()), 3);
    tray_quit(&book, cx);
    assert_eq!(first, cx.update(|cx| decision::current(cx)));
    // Neither a click behind the prompt nor Escape may close a note.
    main.click("close-1");
    main.answer(cx, "escape");
    assert_eq!(cx.update(|cx| cx.windows().len()), 2);
    assert_eq!(main.text(), "Second");
    assert_eq!(floating.text(), "Shared");
    assert_eq!(fs::read_to_string(&a).unwrap(), "");
    assert_eq!(fs::read_to_string(&b).unwrap(), "");
    tray_quit(&book, cx);
    let prompt = cx.update(|cx| decision::current(cx));
    cx.simulate_keystrokes(prompt, "enter");
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(a).unwrap(), "Shared");
    assert_eq!(fs::read_to_string(b).unwrap(), "Second");
    assert!(cx.update(|cx| cx.windows().is_empty()));
}

#[gpui_kit::test]
fn ctrl_w_is_inline_and_tray_cancels_on_close_or_changed_revision(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let book = register(&mut d);
    d.key("ctrl-n");
    d.write("Keep");
    d.key("ctrl-w");
    let prompt = cx.update(|cx| decision::current(cx));
    tray_quit(&book, cx);
    assert_eq!(prompt, cx.update(|cx| decision::current(cx)));
    assert_eq!(cx.update(|cx| cx.windows().len()), 1);
    assert_eq!(prompt, d.window.update(|w, _| w.window_handle()));
    cx.simulate_keystrokes(prompt, "escape");
    cx.run_until_parked();
    assert!(!cx.update(decision::raise));
    tray_quit(&book, cx);
    let desktop = cx.update(|cx| decision::current(cx));
    assert_ne!(prompt, desktop);
    cx.update(|cx| desktop.update(cx, |_, w, _| w.remove_window()).unwrap());
    cx.run_until_parked();
    assert!(!cx.update(decision::raise));
    assert_eq!(d.text(), "Keep");
    tray_quit(&book, cx);
    d.write(" this change");
    d.answer(cx, "enter");
    assert_eq!(d.text(), "Keep this change");
    assert!(d.get(|r, cx| r.doc().unwrap().read(cx).dirty));
    assert_eq!(cx.update(|cx| cx.windows().len()), 1);
}

#[gpui_kit::test]
fn tray_saves_automatic_notes_and_explicit_discard_only_drops_manual_edits(
    cx: &mut TestAppContext,
) {
    let mut main = Desk::new(cx, false);
    let book = register(&mut main);
    main.act(|s, _, cx| s.config(|c| c.auto_save = [true, false], cx));
    main.key("ctrl-n");
    let pinned = main.get(|s, _| s.current_path().unwrap());
    let mut sticky = main.float_current(cx);
    register(&mut sticky);
    sticky.write("manual");
    main.key("ctrl-n");
    main.write("auto");
    let auto = main.get(|s, _| s.current_path().unwrap());
    tray_quit(&book, cx);
    assert_eq!(fs::read_to_string(&auto).unwrap(), "auto");
    let prompt = cx.update(|cx| decision::current(cx));
    cx.simulate_keystrokes(prompt, "shift-tab shift-tab enter");
    cx.run_until_parked();
    assert!(cx.update(|cx| cx.windows().is_empty()));
    assert_eq!(fs::read_to_string(pinned).unwrap(), "");
    assert_eq!(fs::read_to_string(auto).unwrap(), "auto");
}

#[gpui_kit::test]
fn sticky_only_tray_quit_keeps_unsaved_work_after_a_failed_write(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, true);
    let book = register(&mut d);
    d.write("keep my changes");
    let path = d.get(|r, _| r.current_path().unwrap());
    fs::write(&path, "changed on disk").unwrap();
    tray_quit(&book, cx);
    d.answer(cx, "enter");
    assert_eq!(d.text(), "keep my changes");
    assert!(d.get(|s, cx| {
        let note = s.current().unwrap().doc.read(cx);
        note.dirty && note.error.is_some()
    }));
    assert_eq!(fs::read_to_string(path).unwrap(), "changed on disk");
    assert_eq!(cx.update(|cx| cx.windows().len()), 1);
    tray_quit(&book, cx);
    d.answer(cx, "escape");
    assert_eq!(d.text(), "keep my changes");
}

#[gpui_kit::test]
fn tray_quit_does_not_interrupt_a_library_transfer(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let book = register(&mut d);
    book.update(cx, |b, _| b.copying = true);
    tray_quit(&book, cx);
    assert_eq!(cx.update(|cx| cx.windows().len()), 1);
    assert!(!cx.update(decision::raise));
    book.update(cx, |b, _| b.copying = false);
    tray_quit(&book, cx);
    assert!(cx.update(|cx| cx.windows().is_empty()));
}

#[gpui_kit::test]
fn clean_and_auto_only_tray_quits_need_no_dialog(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let book = register(&mut d);
    d.act(|s, _, cx| s.config(|c| c.auto_save = [true; 2], cx));
    d.key("ctrl-n");
    d.write("saved without prompting");
    let path = d.get(|s, _| s.current_path().unwrap());
    tray_quit(&book, cx);
    assert!(cx.update(|cx| cx.windows().is_empty()));
    assert_eq!(fs::read_to_string(path).unwrap(), "saved without prompting");
}
