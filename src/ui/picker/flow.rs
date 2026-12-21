//! GPUI-local mouse/keyboard events only. Each picker starts in a private
//! temporary directory; the callbacks record paths without exporting data.
use super::Picker;
use gpui_kit::{
    AppContext, Context, IntoElement, ParentElement, Render, Styled, TestAppContext,
    VisualTestContext, Window, base::Root, component::WindowExt, div, px, size,
    test::TestWindowExt,
};
use std::{fs, path::PathBuf};

#[derive(Default)]
struct Host(Vec<PathBuf>);
impl Render for Host {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(crate::ui::popup::layer(w, cx))
    }
}

fn click(cx: &mut VisualTestContext, id: &'static str) {
    cx.run_until_parked();
    cx.update(|w, cx| w.render_frame(cx));
    let p = cx
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .center();
    cx.simulate_mouse_move(p, None, Default::default());
    cx.simulate_click(p, Default::default());
    cx.run_until_parked();
}
#[gpui_kit::test]
fn picker_multi_create_overwrite_and_cancel(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir_in(env!("OUT_DIR")).unwrap();
    let root = temp.path();
    fs::create_dir(root.join("dir")).unwrap();
    fs::write(root.join("01.json"), b"1").unwrap();
    fs::write(root.join("02.JSON"), b"2").unwrap();
    fs::write(root.join("skip.txt"), b"n").unwrap();

    cx.update(gpui_kit::init);
    let mut host = None;
    let window = cx.open_window(size(px(1090.), px(728.)), |w, cx| {
        let holder = cx.new(|_| Host::default());
        host = Some(holder.clone());
        Root::new(holder, w, cx)
    });
    let view = host.unwrap();
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    cx.update(|w, cx| {
        cx.set_reduce_motion(true);
        w.activate_window();
    });
    let show = |cx: &mut VisualTestContext, p: Picker, multiple| {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.0.clear();
                if multiple {
                    p.many(w, cx, |v, paths, _, _| v.0 = paths)
                } else {
                    p.pick(w, cx, |v, path, _, _| v.0.push(path))
                }
            })
        });
        cx.run_until_parked();
    };
    let expect = |cx: &mut VisualTestContext, open: bool, names: &[&str]| {
        cx.update(|w, cx| {
            assert_eq!(
                view.read(cx).0,
                names.iter().map(|n| root.join(n)).collect::<Vec<_>>()
            );
            assert_eq!(w.has_active_dialog(cx), open);
        });
    };

    show(cx, Picker::open("Config", &["json"]).at(root), true);
    click(cx, "picker-entry-0");
    click(cx, "picker-entry-1");
    click(cx, "picker-entry-2");
    assert!(cx.debug_bounds("picker-entry-3").is_none());
    click(cx, "picker-confirm");
    expect(cx, false, &["01.json", "02.JSON"]);

    show(cx, Picker::folder("Folder").at(root), false);
    click(cx, "pick-mkdir");
    click(cx, "picker-mkdir-name");
    cx.simulate_input("new");
    click(cx, "picker-confirm");
    assert!(root.join("new").is_dir());
    click(cx, "picker-confirm");
    expect(cx, false, &["new"]);

    let save = || Picker::save("Backup", root.join("01.json"));
    show(cx, save(), false);
    click(cx, "picker-confirm");
    expect(cx, true, &[]);
    fs::write(root.join("01.json"), b"123").unwrap();
    click(cx, "picker-confirm");
    expect(cx, true, &[]);
    click(cx, "picker-confirm");
    expect(cx, false, &["01.json"]);
    show(cx, save(), false);
    click(cx, "picker-confirm");
    click(cx, "picker-cancel");
    expect(cx, false, &[]);
    assert_eq!(fs::read(root.join("01.json")).unwrap(), b"123");
}
