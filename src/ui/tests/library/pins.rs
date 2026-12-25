use super::*;

fn context_action(d: &mut Desk, row: &'static str, id: &'static str) {
    let at = d.bounds(row).center();
    d.window
        .simulate_mouse_down(at, MouseButton::Right, Default::default());
    d.window
        .simulate_mouse_up(at, MouseButton::Right, Default::default());
    d.draw();
    d.click(id);
}

#[gpui_kit::test]
fn list_pin_survives_resort_and_rename_and_is_forgotten_only_after_delete(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let dir = root(&mut d);
    let path = dir.join("Z-last.md");
    let other = dir.join("A-first.md");
    fs::write(&path, "z").unwrap();
    fs::write(&other, "a").unwrap();
    d.click("side-refresh");
    d.act(|s, _, cx| s.sort_by(Sort::Name, false, cx));
    context_action(&mut d, "file-1", "path-pin");
    let pins = |d: &mut Desk| d.get(|s, cx| s.book.read(cx).config.pinned_notes.clone());
    assert_eq!(pins(&mut d).as_slice(), std::slice::from_ref(&path));
    d.click("side-refresh");
    d.click("file-0");
    assert_eq!(
        d.get(|s, _| s.sidebar.selected().cloned()),
        Some(path.clone())
    );
    context_action(&mut d, "file-0", "path-pin");
    assert!(pins(&mut d).is_empty());
    d.click("file-0");
    assert_eq!(
        d.get(|s, _| s.sidebar.selected().cloned()),
        Some(other.clone())
    );
    context_action(&mut d, "file-1", "path-pin");
    context_action(&mut d, "file-0", "path-name");
    name(&mut d, "修改标题");
    let new_path = dir.join("修改标题.md");
    assert_eq!(pins(&mut d).as_slice(), std::slice::from_ref(&new_path));
    context_action(&mut d, "file-0", "path-delete");
    d.click("cancel");
    assert_eq!(pins(&mut d), [new_path]);
    context_action(&mut d, "file-0", "path-delete");
    d.click("confirm");
    assert!(pins(&mut d).is_empty());
    assert_eq!(fs::read_to_string(other).unwrap(), "a");
}
