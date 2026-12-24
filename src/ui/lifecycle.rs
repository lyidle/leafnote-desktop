use super::*;
use crate::i18n::tr;
use gpui_kit::component::WindowExt;

#[derive(Clone, Copy)]
pub(super) enum Action {
    Open,
    Sticky,
    Settings,
    Exit,
}
pub(super) fn name() -> &'static str {
    tr(NAME)
}

pub(super) fn menu() -> [Option<(Action, &'static str, &'static str)>; 6] {
    [
        Some((Action::Open, tr("打开墨页"), "book-open")),
        Some((Action::Sticky, tr("新建便签"), "sticky-note")),
        None,
        Some((Action::Settings, tr("设置"), "settings")),
        None,
        Some((Action::Exit, tr("退出墨页"), "power")),
    ]
}

fn tray_label() -> &'static str {
    if cfg!(target_os = "macos") {
        tr("隐藏到菜单栏")
    } else {
        tr("最小化到托盘")
    }
}

pub(super) fn setting() -> &'static str {
    if cfg!(target_os = "macos") {
        tr("关闭时隐藏到菜单栏")
    } else {
        tr("关闭时最小化到托盘")
    }
}

pub(super) fn hint(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => tr("隐藏后保留打开的笔记和便签"),
        Some(false) => tr("关闭主窗口时退出应用"),
        None => tr("首次关闭主窗口时询问"),
    }
}

pub(super) mod exit;

pub(super) fn install(book: Entity<Session>, cx: &mut App) {
    tray::install(cx, move |action, cx| tray_action(&book, action, cx));
}

pub(super) fn tray_action(book: &Entity<Session>, action: Action, cx: &mut App) {
    if decision::raise(cx) {
        return;
    }
    let main = book.read(cx).main.clone();
    if matches!(action, Action::Exit) {
        exit::request(book.clone(), None, cx);
    } else if matches!(action, Action::Sticky) {
        launch(book.clone(), true, vec![], None, cx);
    } else if let Some((view, window)) = main {
        let _ = window.update(cx, |_, w, cx| {
            let _ = view.update(cx, |s, cx| {
                tray::show(w, cx);
                if matches!(action, Action::Settings)
                    && !w.has_active_dialog(cx)
                    && s.dialog.is_none()
                    && s.activity.is_none()
                    && s.preferences.is_none()
                {
                    if s.gallery.is_some() {
                        s.end_gallery(w, cx);
                    }
                    s.settings_for(0, w, cx);
                }
            });
        });
    } else {
        let settings = matches!(action, Action::Settings).then_some(0);
        launch(book.clone(), false, vec![], settings, cx);
    }
}

impl Room {
    pub(super) fn remember_close(&mut self, minimize: bool, cx: &mut Cx) -> bool {
        let result = self.book.update(cx, |s, cx| {
            let mut cfg = s.config.clone();
            cfg.minimize_to_tray = Some(minimize);
            s.store.save(&cfg)?;
            s.config = cfg;
            cx.notify();
            Ok::<_, anyhow::Error>(())
        });
        if let Err(e) = result {
            self.result(Err(e), "", cx);
            return false;
        }
        true
    }
    pub(super) fn close_requested(&mut self, w: &mut Window, cx: &mut Cx) {
        if decision::raise(cx) {
            return;
        }
        if w.has_active_dialog(cx) || self.dialog.is_some() || self.pending_close.is_some() {
            return;
        }
        if self.sticky || self.activity.is_some() {
            self.close_window(w, cx);
        } else if let Some(minimize) = self.book.read(cx).config.minimize_to_tray {
            self.finish_window_close(minimize, w, cx);
        } else {
            self.prompt_close(w, cx);
        }
    }

    fn prompt_close(&mut self, w: &mut Window, cx: &mut Cx) {
        let owner = cx.weak_entity();
        let window = w.window_handle();
        decision::Question {
            title: tr("关闭主窗口"),
            detail: format!(
                "{}\n{}",
                tr("隐藏后保留打开的笔记和便签"),
                tr("选择会自动保存，可在常规设置中更改此选项。")
            ),
            accept: tray_label(),
            alternative: Some(tr("直接退出")),
        }
        .open(Some(window), cx, move |answer, cx| {
            if answer == decision::Answer::Cancel {
                return;
            }
            let tray = answer == decision::Answer::Accept;
            let _ = window.update(cx, |_, w, cx| {
                let _ = owner.update(cx, |s, cx| {
                    if s.remember_close(tray, cx) || !tray {
                        s.finish_window_close(tray, w, cx);
                    }
                });
            });
        });
    }

    fn finish_window_close(&mut self, minimize: bool, w: &mut Window, cx: &mut Cx) {
        if minimize {
            if !tray::hide(w, cx) {
                self.msg(tr("托盘暂不可用，窗口已最小化"), cx);
                w.minimize_window();
            }
        } else {
            self.close_window(w, cx);
        }
    }
}
