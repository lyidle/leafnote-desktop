//! The setup window uses the same labels and GPUI locale as the editor.
use super::*;
use crate::i18n::{self, Language};
pub(super) fn title() -> &'static str {
    tr(ui::NAME)
}

impl Wizard {
    pub(super) fn locked(&self) -> bool {
        self.step.busy() || self.saving_language
    }

    pub(super) fn language_picker(&self, ink: Ink, cx: &Cx) -> impl IntoElement + use<> {
        let target = cx.weak_entity();
        row()
            .control_id("setup-language")
            .child(ui::chrome::language_menu(
                self.choices.language,
                None,
                self.locked(),
                ink,
                cx,
                move |language, w, cx| {
                    let _ = target.update(cx, |s, cx| s.select_language(language, w, cx));
                },
            ))
    }

    pub(super) fn select_language(&mut self, language: Language, w: &mut Window, cx: &mut Cx) {
        if self.locked() || self.choices.language == language {
            return;
        }
        self.choices.language = language;
        language.activate();
        component::set_locale(i18n::tag());
        w.set_window_title(title());
        self.error = None;
        if self.step == Step::Finished && !self.remove {
            // The installer already committed the other choices. Only update the
            // language, without repeating login or file-association requests.
            let spec = self.spec.clone();
            self.saving_language = true;
            cx.spawn_in(w, async move |view, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move { integration::save_language(&spec, language) })
                    .await;
                let _ = view.update(cx, |s, cx| {
                    s.saving_language = false;
                    if let Err(error) = result {
                        s.error = Some(tf(
                            "无法保存安装选项 · {0}",
                            &[&crate::i18n::user_error(&error)],
                        ));
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }
}
