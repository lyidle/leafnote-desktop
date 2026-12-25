use super::*;
use crate::storage::manage::Deletion;

#[gpui_kit::test]
fn batch_keeps_images_and_protects_cancelled_or_changed_notes(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let root = root(&mut d);
    let a = root.join("A.md");
    let b = root.join("B.md");
    let c = root.join("C.md");
    let image = crate::markdown::media::persist_image(&a, b"image", "png").unwrap();
    fs::write(&a, &image).unwrap();
    fs::write(&b, "B").unwrap();
    fs::write(&c, "C").unwrap();
    d.click("side-refresh");
    d.act(|s, _, cx| s.sort_by(Sort::Name, false, cx));
    d.click("batch-start");
    // Row zero is the unselectable assets folder.
    d.click("file-0");
    d.click("file-1");
    d.click("file-2");
    d.click("batch-delete");
    assert_eq!(
        d.get(|s, _| match &s.dialog {
            Some(Dialog::Delete(p)) => {
                assert_eq!(p.attachments(), 0);
                p.targets().to_vec()
            }
            _ => panic!("missing selection confirmation"),
        }),
        [a.clone(), b.clone()]
    );
    d.click("cancel");
    assert!(a.is_file() && b.is_file());
    d.key("escape");
    assert!(!d.get(|s, _| s.sidebar.batch_active()));
    let profile = d.get(|s, cx| s.book.read(cx).store.root.clone());
    let plan = Deletion::inspect_selection(&root, &[a.clone(), b.clone()], &profile).unwrap();
    fs::write(&b, "B was changed").unwrap();
    assert!(plan.apply_checked(&Default::default()).is_err());
    assert!(a.is_file() && b.is_file());
    d.click("batch-start");
    d.click("batch-all");
    d.click("file-3");
    d.click("batch-delete");
    d.click("confirm");
    assert!(!a.exists() && !b.exists());
    assert_eq!(fs::read_to_string(c).unwrap(), "C");
    assert!(!d.get(|s, _| s.sidebar.batch_active()));
    let attachment = fs::read_dir(root.join("assets"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(fs::read(attachment).unwrap(), b"image");
}

#[gpui_kit::test]
fn batch_checks_destinations_and_only_moves_selected_notes(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let dir = root(&mut d);
    let dest = dir.join("笔记本");
    fs::create_dir(&dest).unwrap();
    fs::write(dir.join("A.md"), "first").unwrap();
    fs::write(dir.join("B.md"), "second").unwrap();
    fs::write(dest.join("B.md"), "original").unwrap();
    fs::write(dir.join("other.bin"), "unchanged").unwrap();
    d.click("side-refresh");
    d.click("batch-start");
    d.click("batch-all");
    d.act(|s, _, cx| s.move_marked(dest.clone(), cx));
    assert!(dir.join("A.md").exists() && dir.join("B.md").exists());
    assert_eq!(fs::read_to_string(dest.join("B.md")).unwrap(), "original");
    assert!(d.get(|s, _| s.sidebar.batch_active()));
    let other = dir.join("另一组");
    fs::create_dir(&other).unwrap();
    d.act(|s, _, cx| s.move_marked(other.clone(), cx));
    assert_eq!(fs::read_to_string(other.join("A.md")).unwrap(), "first");
    assert_eq!(fs::read_to_string(other.join("B.md")).unwrap(), "second");
    assert!(dir.join("other.bin").is_file());
    assert!(!d.get(|s, _| s.sidebar.batch_active()));
}

#[gpui_kit::test]
fn batch_modifiers_precede_single_click_open(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let root = root(&mut d);
    for item in ["A.md", "B.md", "C.md"] {
        fs::write(root.join(item), item).unwrap();
    }
    d.click("side-refresh");
    d.act(|s, _, cx| s.book.update(cx, |b, _| b.config.single_click_open = true));
    let first = d.bounds("file-0").center();
    d.window.simulate_click(
        first,
        gpui_kit::Modifiers {
            control: !cfg!(target_os = "macos"),
            platform: cfg!(target_os = "macos"),
            ..Default::default()
        },
    );
    d.draw();
    let last = d.bounds("file-2").center();
    d.window.simulate_click(
        last,
        gpui_kit::Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    d.draw();
    d.key(if cfg!(target_os = "macos") {
        "cmd-backspace"
    } else {
        "delete"
    });
    assert!(d.get(|s, _| matches!(&s.dialog,Some(Dialog::Delete(p)) if p.count() == 3)));
    d.click("cancel");
    d.click("batch-end");
    assert!(!d.get(|s, _| s.sidebar.batch_active()));
}
