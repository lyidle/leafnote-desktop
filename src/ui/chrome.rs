//! App title bar and controls shared with setup. GPUI handles Windows caption
//! hit tests and AppKit owns the traffic lights.
use super::*;
use crate::ui::popup::MenuHint as _;
use crate::{
    domain::settings::Startup,
    i18n::{Language, tr},
};
use component::{
    Disableable, Sizable,
    button::{Button, ButtonCustomVariant, ButtonVariants},
};
use gpui_kit::prelude::FluentBuilder;

/// On an actual page change, fade in the new surface without capturing
/// a second frame. No task, polling or animation on first paint or edits.
pub(crate) struct Transition<K> {
    last: Option<K>,
    started: Option<Instant>,
}

impl<K> Default for Transition<K> {
    fn default() -> Self {
        Self {
            last: None,
            started: None,
        }
    }
}

impl<K: PartialEq> Transition<K> {
    pub(crate) fn opacity(&mut self, current: K, w: &Window, cx: &App) -> f32 {
        let changed = self
            .last
            .replace(current)
            .is_some_and(|old| Some(&old) != self.last.as_ref());
        if cx.reduce_motion() || !w.is_visible() {
            self.started = None;
        } else if changed {
            self.started = Some(Instant::now());
        }
        let Some(start) = self.started else { return 1. };
        let remaining = 1. - start.elapsed().as_secs_f32() / 0.135;
        if remaining <= 0. {
            self.started = None;
            return 1.;
        }
        w.request_animation_frame();
        1. - 0.22 * remaining * remaining
    }
}

pub(crate) fn control(d: Stateful<Div>) -> Stateful<Div> {
    d.occlude().on_mouse_down(MouseButton::Left, |_, w, cx| {
        w.prevent_default();
        cx.stop_propagation();
    })
}

fn menu_button(
    id: &'static str,
    glyph: &'static str,
    hint: &'static str,
    i: Ink,
    cx: &App,
) -> Button {
    Button::new(id)
        .custom(
            ButtonCustomVariant::new(cx)
                .foreground(rgb(i.sub).into())
                .hover_foreground(rgb(i.highlight()).into()),
        )
        .small()
        .compact()
        .cursor_pointer()
        .accessibility_label(hint)
        .child(
            div()
                .id("hint")
                .child(icon(glyph, 16., i.sub))
                .menu_hint(move |w, cx| component::tooltip::Tooltip::new(hint).build(w, cx)),
        )
}

pub(crate) fn language_menu<F: Fn(Language, &mut Window, &mut App) + Clone + 'static>(
    selected: Language,
    icon_width: Option<Pixels>,
    disabled: bool,
    i: Ink,
    cx: &App,
    choose: F,
) -> impl IntoElement + use<F> {
    let mut button = menu_button("select-language", "languages", tr("界面语言"), i, cx);
    if let Some(width) = icon_width {
        button = button.w(width).h(px(30.)).p_0();
    } else {
        button = button.child(
            row()
                .gap(px(6.))
                .h(px(30.))
                .text_size(px(14.))
                .child(i18n::active_name())
                .child(icon("chevron-down", 13., i.sub)),
        );
    }
    if disabled {
        return button.disabled(true).into_any_element();
    }
    button
        .on_click(move |e, w, cx| {
            let items = Language::ALL
                .into_iter()
                .enumerate()
                .map(|(k, language)| {
                    let choose = choose.clone();
                    popup::Item::new(
                        format!("lang-{k}"),
                        "languages",
                        language.label(),
                        move |w, cx| choose(language, w, cx),
                    )
                    .checked(language == selected)
                })
                .collect();
            let mut anchor = e.position();
            anchor.x -= px(180.);
            anchor.y += px(16.);
            popup::open(anchor, items, i.menu(), w, cx);
        })
        .into_any_element()
}

pub(crate) fn compact_title(w: &Window) -> bool {
    !cfg!(target_os = "macos") && w.viewport_size().width < px(550.)
}

pub(crate) fn title_bar(
    w: &Window,
    i: Ink,
    sticky: bool,
    title: impl Into<SharedString>,
    left: Div,
    actions: Div,
) -> TitleBar {
    let mac = cfg!(target_os = "macos");
    let leading = cfg!(windows) && !sticky;
    // The Windows control strip is always 3 × 34. On a narrow sticky
    // keep vertical hit targets intact and collapse horizontal gaps.
    let compact = compact_title(w);
    let gap = if compact { 0. } else { 4. };
    let margin = if compact { 2. } else { 6. };
    let mac_side = 150.;
    let mut actions = actions.gap(px(gap)).flex_shrink_0();
    if mac {
        actions = actions.w(px(mac_side)).justify_end().pr(px(10.));
    } else {
        actions = actions.child(
            div()
                .w(px(1.))
                .h(px(17.))
                .mx(px(margin))
                .bg(rgb(i.border))
                .control_id("caption-divider"),
        );
    }
    let title = title.into();
    // Keep short captions on the window centreline. A long sticky name can
    // borrow the unused space after the pin before it needs an ellipsis.
    let title_width = if sticky && !mac {
        let font_size = if compact { 14. } else { 16. };
        title
            .chars()
            .take(80)
            .map(|ch| if ch.is_ascii() { 0.59 } else { 1.0 })
            .sum::<f32>()
            * font_size
            + 5.
    } else {
        0.
    };
    let caption = row()
        .min_w_0()
        .overflow_hidden()
        .gap(px(if compact { 4. } else { 7. }))
        .when(!sticky, |d| {
            d.child(brand(i, if compact { 19. } else { 23. }))
        })
        .child(
            strong(title, if compact { 14. } else { 16. }, i.text)
                .min_w_0()
                .truncate(),
        )
        .control_id("window-caption");
    let bar = TitleBar::new()
        .window_controls(!mac)
        .pl(px(if leading { 10. } else { 0. }))
        .bg(rgb(i.paper))
        .border_color(rgb(i.border))
        .text_color(rgb(i.text));
    if leading {
        // Only the button consumes mouse events. The remaining row is draggable.
        return bar
            .child(caption.flex_shrink_0())
            .child(left.flex_1().min_w_0())
            .child(actions);
    }
    let right = if mac {
        mac_side
    } else {
        let native = f32::from(component::TITLE_BAR_HEIGHT) * 3.;
        let tools = if compact { 72. } else { 98. };
        native + tools + gap + 2. * margin + 1.
    };
    let leading_width = if sticky && !mac {
        (f32::from(w.viewport_size().width) - right - title_width).clamp(80., right)
    } else {
        right
    };
    let available = (w.viewport_size().width - px(right + leading_width)).max(px(0.));
    bar.child(
        left.w(px(leading_width))
            .flex_shrink_0()
            .pl(px(if mac { 80. } else { 9. })),
    )
    .child(
        row()
            .flex_1()
            .min_w_0()
            .max_w(available)
            .overflow_hidden()
            .justify_center()
            .child(caption.max_w(available)),
    )
    .child(actions)
}

/// Fixed hit targets keep the three choices stable across translations and
/// selection changes. Both surfaces use identical labels and selection state.
pub(crate) fn startup_choices(
    prefix: &'static str,
    selected: Startup,
    i: Ink,
    choose: impl Fn(Startup, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let mut choices = row()
        .control_id("startup-choices")
        .gap(px(2.))
        .flex_shrink_0()
        .role(Role::RadioGroup)
        .aria_label(tr("登录时启动"));
    for (mode, title) in Startup::CHOICES {
        let width = match mode {
            Startup::Off => 50.,
            Startup::Standard => 72.,
            Startup::Early => 104.,
        };
        let choose = choose.clone();
        let name = tr(title);
        choices = choices.child(
            pill(format!("{prefix}-{mode:?}"), name, i, mode == selected)
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_toggled((mode == selected).into())
                .w(px(width))
                .px(px(1.))
                .text_size(px(13.))
                .rounded_full()
                .on_click(move |_, w, cx| choose(mode, w, cx)),
        );
    }
    row().child(choices)
}
