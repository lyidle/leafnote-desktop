use super::{Kind, Picker};

#[test]
fn native_prompts_preserve_original_paths_and_filters() {
    let dir = std::path::Path::new(env!("OUT_DIR")).join("Sample folder");
    let open = Picker::open("Open", &["MD", "markdown"]).at(&dir);
    assert_eq!(open.filters(), ["md", "markdown"]);
    assert_eq!(open.start.as_ref(), Some(&dir));
    let folder = Picker::folder("Folder").at(&dir);
    assert_eq!(folder.kind, Kind::Folder);
    assert!(folder.filters().is_empty());
    let save = Picker::save("Export", dir.join("Résumé 01.projects.JSON"));
    assert_eq!(save.filters(), ["json"]);
    assert_eq!(save.filename, "Résumé 01.projects.JSON");
    assert_eq!(save.start, Some(dir));
    assert!(Picker::save("Save", "notes").filters().is_empty());
}
