//! The draft belongs to the settings window. Its inputs and subscriptions
//! only exist while this editor is open. Only Save touches the shared Session.
mod controls;

use super::*;
use super::{picker::Pointer, value::Format};
use std::cell::Cell;

pub(in crate::ui::settings) struct Draft {
    previous: String,
    name: Entity<InputState>,
    name_error: Option<String>,
    fields: [Entity<InputState>; 3],
    _subscriptions: [Subscription; 3],
    pub(super) seed: Hsb,
    pub(super) tune: Tuning,
    mode: Mode,
    invalid: [bool; 3],
    pub(super) pointer: Pointer,
    scroll: ScrollHandle,
    preview: Cell<Option<(u32, Tuning, bool, Ink)>>,
}

impl Draft {
    fn new(previous: String, source: Scheme, mode: Mode, w: &mut Window, cx: &mut Cx) -> Self {
        let seed = Hsb::from_rgb(source.color);
        let values = seed.fields(Format::ALL[source.tune.format as usize]);
        let fields = values.map(|value| cx.new(|cx| InputState::new(w, cx).default_value(value)));
        let subscriptions =
            std::array::from_fn(|index| cx.subscribe_in(&fields[index], w, Room::scheme_input));
        let name = cx.new(|cx| {
            InputState::new(w, cx)
                .default_value(source.name)
                .placeholder(tr("为配色命名"))
        });
        cx.subscribe(&name, |s, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change)
                && let Some(draft) = s.preferences.as_mut().and_then(|p| p.draft.as_mut())
                && draft.name_error.take().is_some()
            {
                cx.notify();
            }
        })
        .detach();
        Self {
            previous,
            name,
            name_error: None,
            fields,
            _subscriptions: subscriptions,
            seed,
            tune: source.tune,
            mode,
            invalid: [false; 3],
            pointer: Default::default(),
            scroll: ScrollHandle::new(),
            preview: Cell::new(None),
        }
    }

    fn format(&self) -> Format {
        Format::ALL[self.tune.format as usize]
    }

    pub(super) fn ink(&self, dark: bool) -> Ink {
        let rgb = self.seed.rgb();
        if let Some((seed, tune, mode, ink)) = self.preview.get()
            && (seed, tune, mode) == (rgb, self.tune, dark)
        {
            return ink;
        }
        let ink = Ink::seed(rgb, self.tune, presets::original(&self.previous), dark);
        self.preview.set(Some((rgb, self.tune, dark, ink)));
        ink
    }

    fn sync(&mut self, w: &mut Window, cx: &mut Cx) {
        self.invalid = [false; 3];
        for (field, value) in self.fields.iter().zip(self.seed.fields(self.format())) {
            if field.read(cx).value().as_ref() != value {
                field.update(cx, |v, cx| v.set_value(value, w, cx));
            }
        }
        cx.notify();
    }

    pub(super) fn set_seed(&mut self, color: Hsb, w: &mut Window, cx: &mut Cx) {
        if self.seed != color || self.invalid.contains(&true) {
            self.seed = color;
            self.sync(w, cx);
        }
    }

    pub(super) fn set_contrast(&mut self, value: i16, cx: &mut Cx) {
        let value = value.clamp(-100, 100);
        if value != self.tune.contrast {
            self.tune.contrast = value;
            cx.notify();
        }
    }
}

impl Preferences {
    pub(in crate::ui) fn preview(&self, system_dark: bool) -> Option<(Ink, bool)> {
        let d = self.draft.as_ref()?;
        let dark = d.mode.dark(system_dark);
        Some((d.ink(dark), dark))
    }
}

impl Room {
    fn draft_mut(&mut self) -> Option<&mut Draft> {
        self.preferences.as_mut()?.draft.as_deref_mut()
    }

    fn scheme_input(
        &mut self,
        field: &Entity<InputState>,
        event: &InputEvent,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(d) = self.draft_mut() else { return };
        let Some(index) = d.fields.iter().position(|v| v == field) else {
            return;
        };
        let format = d.format();
        if index >= format.channels().len() {
            return;
        }
        match event {
            InputEvent::Change => {
                let value = field.read(cx).value();
                if value.as_ref() == d.seed.fields(format)[index] {
                    // Programmatic refreshes must not round untouched channels.
                    d.invalid[index] = false;
                } else if let Some(next) = d.seed.edit(format, index, &value) {
                    d.seed = next;
                    d.invalid[index] = false;
                } else {
                    d.invalid[index] = true;
                }
                cx.notify();
            }
            InputEvent::PressEnter { .. } if !d.invalid.contains(&true) => d.sync(w, cx),
            InputEvent::PressEnter { .. } => self.msg(tr("请检查颜色数值"), cx),
            _ => {}
        }
    }

    pub(super) fn begin_scheme(
        &mut self,
        old: Option<&str>,
        reset: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(p) = self.preferences.as_mut() else {
            return;
        };
        let profile = &self.book.read(cx).config.profiles[p.target];
        let colors = &profile.colors;
        let scheme = if let Some(name) = old {
            if reset && let Some(preset) = presets::original(name) {
                preset.scheme()
            } else if let Some(saved) = colors.get(name) {
                saved
            } else {
                self.msg(tr("配色已移除"), cx);
                return;
            }
        } else {
            Scheme {
                name: colors.unique(tr("我的配色")),
                ..colors.active()
            }
        };
        let mode = profile.mode;
        p.picker = None;
        p.draft = Some(Box::new(Draft::new(
            old.unwrap_or_default().into(),
            scheme,
            mode,
            w,
            cx,
        )));
        self.focus.focus(w, cx);
        self.notice = None;
        self.dissolve(w, cx);
        cx.notify();
    }

    pub(in crate::ui) fn cancel_scheme(&mut self, w: &mut Window, cx: &mut Cx) -> bool {
        if self
            .preferences
            .as_mut()
            .and_then(|p| {
                p.picker = None;
                p.draft.take()
            })
            .is_none()
        {
            return false;
        }
        self.focus.focus(w, cx);
        self.dissolve(w, cx);
        self.notice = None;
        cx.notify();
        true
    }

    pub(in crate::ui) fn select_color_mode(
        &mut self,
        target: usize,
        mode: Mode,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if let Some(p) = &mut self.preferences {
            p.picker = None;
            if let Some(d) = &mut p.draft {
                if d.mode != mode {
                    let before = d.ink(d.mode.dark(system_dark(w)));
                    d.mode = mode;
                    self.begin_reveal(before, w.mouse_position(), w, cx);
                    cx.notify();
                }
                return;
            }
            if let Some(d) = &mut p.code_draft {
                d.mode = mode;
                cx.notify();
                return;
            }
        }
        if self.book.read(cx).config.profiles[target].mode != mode {
            self.set_mode(target, mode, w, cx);
        }
    }

    fn save_scheme(&mut self, w: &mut Window, cx: &mut Cx) -> Result<()> {
        let Some(p) = &mut self.preferences else {
            return Ok(());
        };
        let Some(d) = &mut p.draft else { return Ok(()) };
        anyhow::ensure!(!d.invalid.contains(&true), tr("请检查颜色数值"));
        let target = p.target;
        let mode = d.mode;
        let added = d.previous.is_empty();
        let mut colors = self.book.read(cx).config.profiles[target].colors.clone();
        let name = if presets::original(&d.previous).is_some() {
            d.previous.clone()
        } else {
            d.name.read(cx).value().trim().to_owned()
        };
        colors
            .save(
                &d.previous,
                Scheme {
                    name,
                    color: d.seed.rgb(),
                    tune: d.tune,
                },
            )
            .inspect_err(|error| {
                if presets::original(&d.previous).is_none() {
                    d.name_error = Some(crate::i18n::user_error(error));
                }
            })?;
        let index = colors.custom().count();
        self.config(
            |cfg| {
                cfg.set_mode(target, mode);
                cfg.change_profile(target, |p| p.colors = colors);
            },
            cx,
        );
        self.cancel_scheme(w, cx);
        if added && let Some(p) = &mut self.preferences {
            p.show_custom(index);
        }
        Ok(())
    }

    pub(super) fn edit_scheme(
        &self,
        d: &Draft,
        p: &Preferences,
        i: Ink,
        w: &Window,
        cx: &Cx,
    ) -> Div {
        let target = p.target;
        let compact = w.viewport_size().width < px(1000.) || w.viewport_size().height < px(650.);
        let name = d.previous.clone();
        let reset = if presets::original(&name).is_some() {
            tr("还原预设")
        } else {
            tr("重置")
        };
        let header = section_head(
            if name.is_empty() {
                tr("新增配色")
            } else {
                tr("编辑配色")
            },
            if target == 0 {
                tr("实时预览，保存后应用到主窗口。")
            } else {
                tr("实时预览，保存后应用到便签。")
            },
            i,
            compact,
        )
        .child(
            tool("reset-look", "rotate-ccw", reset, i)
                .size(px(if compact { 30. } else { 34. }))
                .on_click(cx.listener(move |s, _, w, cx| {
                    s.begin_scheme((!name.is_empty()).then_some(name.as_str()), true, w, cx)
                })),
        )
        .child(
            color_button("cancel-look", tr("取消"), "", i, false, compact).on_click(cx.listener(
                |s, _, w, cx| {
                    s.cancel_scheme(w, cx);
                },
            )),
        )
        .child(
            color_button("save-look", tr("保存并使用"), "check", i, true, compact).on_click(
                cx.listener(|s, _, w, cx| {
                    let result = s.save_scheme(w, cx);
                    if s.preferences
                        .as_ref()
                        .and_then(|p| p.draft.as_ref())
                        .is_some_and(|d| d.name_error.is_some() || d.invalid.contains(&true))
                    {
                        cx.notify();
                    } else {
                        s.result(result, tr("配色已保存"), cx);
                    }
                }),
            ),
        );
        let body = row()
            .items_start()
            .w_full()
            .flex_shrink_0()
            .gap(px(if compact { 10. } else { 16. }))
            .child(d.spectrum(i, compact, cx))
            .child(d.tuning(p, i, compact, cx));
        let form = col()
            .id("edit-scheme")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&d.scroll)
            .child(strip(body));
        col()
            .size_full()
            .min_w_0()
            .min_h_0()
            .gap(px(if compact { 9. } else { 14. }))
            .child(strip(header))
            .child(with_bar(
                grow().relative().overflow_hidden().child(form),
                "scheme-editor-scroll",
                &d.scroll,
                i,
            ))
    }
}
