use super::*;
use crate::{domain::settings::Startup, storage};

#[gpui_kit::test]
fn portable_and_installed_settings_expose_the_same_system_choices(cx: &mut TestAppContext) {
    let mut d = Desk::sized(cx, false, 800., 544.);
    let home = d._tmp.path().to_owned();
    let exe = if cfg!(windows) {
        home.join("LeafNote.exe")
    } else {
        home.join("LeafNote.app/Contents/MacOS/LeafNote")
    };
    for portable in [false, true] {
        if portable {
            fs::write(home.join(storage::FLAG), "1").unwrap();
            let root = storage::normal_path(&storage::data_dir_for(&exe).unwrap()).unwrap();
            assert_eq!(root, d.get(|s, cx| s.book.read(cx).store.root.clone()));
        }
        d.click("settings");
        for (mode, _) in Startup::CHOICES {
            assert!(d.position(&format!("boot-{mode:?}")).is_some());
        }
        d.click("prefs-Associations");
        d.bounds("links-refresh");
        d.click("links-refresh");
        assert!(d.get(|s, _| s.link_edits().is_empty()));
        #[cfg(windows)]
        {
            d.bounds("bind-markdown");
            d.click("associate-md");
            assert_eq!(d.get(|s, _| s.link_edits().bind), vec!["md"]);
            d.click("associate-md");
            assert!(d.get(|s, _| s.link_edits().is_empty()));
            d.click("bind-markdown");
            assert_eq!(
                d.get(|s, _| s.link_edits().bind),
                crate::platform::associations::markdown()
            );
            d.bounds("save-links");
            d.click("links-refresh");
            assert!(d.get(|s, _| s.link_edits().is_empty()));
            d.window.deactivate_window();
            d.act(|s, _, cx| {
                s.preferences.as_mut().unwrap().invalidate();
                cx.notify();
            });
            assert!(d.position("bind-markdown").is_none());
            d.window.update(|w, _| w.activate_window());
            d.draw();
            d.bounds("bind-markdown");
            for ext in storage::index::EXTENSIONS {
                assert!(d.position(&format!("associate-{ext}")).is_some());
            }
        }
        d.click("leave-settings");
        d.bounds("welcome-create");
        assert_eq!(d.get(|s, cx| s.book.read(cx).config.startup), Startup::Off);
    }
}
