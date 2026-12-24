//! Lightweight menu layer shared by windows and setup. Closing keeps the
//! outgoing panel alive just long enough to animate; no delayed callbacks.
use super::motion::Motion;
use super::style::ControlId;
use crate::i18n::tr;
use gpui_kit::component::input;

use gpui_kit::*;
use std::{collections::HashMap, rc::Rc};

#[derive(Clone, Copy)]
pub(crate) struct Colors {
    pub paper: u32,
    pub text: u32,
    pub sub: u32,
    pub hover: u32,
    pub accent: u32,
    pub border: u32,
    pub danger: u32,
}

// Tooltips are painted after deferred menus. A stationary pointer may
// finish the tooltip delay just after the button opened its menu. Check
// the window's panel on each tooltip render, including its closing frame.
struct Hint(AnyView);
impl Render for Hint {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hidden = cx
            .try_global::<Hosts>()
            .and_then(|h| h.0.get(&w.window_handle().window_id()))
            .is_some_and(|panel| !panel.read(cx).rows.is_empty());
        if hidden {
            div().size_0().into_any_element()
        } else {
            self.0.clone().into_any_element()
        }
    }
}
pub(crate) trait MenuHint: StatefulInteractiveElement {
    fn menu_hint(self, build: impl Fn(&mut Window, &mut App) -> AnyView + 'static) -> Self {
        self.tooltip(move |w, cx| {
            let hint = Hint(build(w, cx));
            cx.new(|_| hint).into()
        })
    }
}
impl<T: StatefulInteractiveElement> MenuHint for T {}

type Callback = Rc<dyn Fn(&mut Window, &mut App)>;
#[derive(Clone)]
pub(crate) struct Item {
    children: Vec<Item>,
    label: SharedString,
    icon: &'static str,
    hint: Option<SharedString>,
    id: SharedString,
    checked: bool,
    danger: bool,
    divider: bool,
    hit: Callback,
}
impl Item {
    pub(crate) fn new(
        id: impl Into<SharedString>,
        icon: &'static str,
        label: impl Into<SharedString>,
        hit: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            children: vec![],
            label: label.into(),
            icon,
            hint: None,
            id: id.into(),
            checked: false,
            danger: false,
            divider: false,
            hit: Rc::new(hit),
        }
    }
    pub(crate) fn submenu(mut self, rows: Vec<Item>) -> Self {
        self.children = rows;
        self
    }
    pub(crate) fn checked(mut self, on: bool) -> Self {
        self.checked = on;
        self
    }
    pub(crate) fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    pub(crate) fn separate(mut self) -> Self {
        self.divider = true;
        self
    }
    pub(crate) fn hint(mut self, text: impl Into<SharedString>) -> Self {
        self.hint = Some(text.into());
        self
    }
}
impl Global for Colors {}

fn measure(rows: &[Item]) -> (Pixels, f32) {
    let wide = rows.iter().any(|r| r.hint.is_some());
    let chars = rows
        .iter()
        .map(|r| {
            r.label
                .chars()
                .map(|x| if x.is_ascii() { 8. } else { 15. })
                .sum::<f32>()
        })
        .fold(0.0, f32::max);
    let width = px((chars + if wide { 195. } else { 83. }).clamp(206., 392.));
    let padding = 14. + rows.iter().filter(|r| r.divider).count() as f32 * 7.;
    (width, padding)
}

#[cfg(not(target_os = "linux"))]
pub(super) fn tray_size(rows: &[Item]) -> Size<Pixels> {
    let (width, padding) = measure(rows);
    size(width, px(padding + rows.len() as f32 * 35.))
}

#[cfg(not(target_os = "linux"))]
pub(super) fn tray_panel(
    rows: Vec<Item>,
    colors: Colors,
    w: &mut Window,
    cx: &mut App,
) -> Entity<impl Render + use<>> {
    super::motion::sync_system(cx);
    let _ = layer(w, cx);
    let host = cx.global::<Hosts>().0[&w.window_handle().window_id()].clone();
    host.update(cx, |p, _| p.transient = true);
    #[cfg(windows)]
    clip_tray_window(w);
    open(Point::default(), rows, colors, w, cx);
    host
}

// Buttons are measured after layout. Cursor location is reserved for
// context menus, so pressing opposite edges or using the keyboard gives
// exactly the same placement.
#[derive(Clone, Copy)]
pub(crate) enum Anchor {
    Pointer(Point<Pixels>),
    Control(Bounds<Pixels>, bool),
}
impl From<Point<Pixels>> for Anchor {
    fn from(point: Point<Pixels>) -> Self {
        Self::Pointer(point)
    }
}

pub(crate) fn trigger<E: IntoElement>(
    right: bool,
    build: impl FnOnce(Rc<dyn Fn() -> Anchor>) -> E,
) -> Div {
    let rect = Rc::new(std::cell::Cell::new(Bounds::default()));
    let saved = rect.clone();
    let button = build(Rc::new(move || Anchor::Control(saved.get(), right)));
    div()
        .flex_shrink_0()
        .on_children_prepainted(move |bounds, _, _| {
            if let Some(b) = bounds.first() {
                rect.set(*b);
            }
        })
        .child(button)
}

fn placement(anchor: Anchor, screen: Size<Pixels>, need: Size<Pixels>) -> (Bounds<Pixels>, bool) {
    let gutter = px(8.).min(screen.width / 4.).min(screen.height / 4.);
    let width = need.width.min(screen.width - gutter * 2.);
    let max_height = screen.height - gutter * 2.;
    let (left, top, height, above) = match anchor {
        Anchor::Pointer(p) => {
            let height = need.height.min(max_height);
            let x = if p.x + width + gutter > screen.width {
                p.x - width
            } else {
                p.x
            };
            let above = p.y + height + gutter > screen.height;
            (x, if above { p.y - height } else { p.y }, height, above)
        }
        Anchor::Control(rect, right) => {
            let gap = px(5.);
            let below = screen.height - gutter - rect.bottom() - gap;
            let over = rect.top() - gap - gutter;
            let above = below < need.height && over > below;
            let space = if above { over } else { below };
            let height = need.height.min(space.max(px(45.))).min(max_height);
            let preferred = if right {
                rect.right() - width
            } else {
                rect.left()
            };
            let alternate = if right {
                rect.left()
            } else {
                rect.right() - width
            };
            let fits = |v| v >= gutter && v + width + gutter <= screen.width;
            let x = if !fits(preferred) && fits(alternate) {
                alternate
            } else {
                preferred
            };
            let y = if above {
                rect.top() - gap - height
            } else {
                rect.bottom() + gap
            };
            (x, y, height, above)
        }
    };
    let origin = point(
        left.min(screen.width - gutter - width).max(gutter),
        top.min(screen.height - gutter - height).max(gutter),
    );
    (Bounds::new(origin, size(width, height)), above)
}

// A transparent native popup can still acquire an opaque backdrop outside
// its client surface on Windows. Clip the actual HWND to its rounded bounds.
#[cfg(windows)]
fn clip_tray_window(w: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn},
        UI::WindowsAndMessaging::GetWindowRect,
    };
    let Ok(handle) = HasWindowHandle::window_handle(w) else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    let hwnd = win.hwnd.get() as _;
    let mut rect = RECT::default();
    let d = (w.scale_factor() * 20.).round() as i32;
    // SAFETY: the borrowed HWND belongs to this popup. Windows owns the
    // region only after a successful SetWindowRgn.
    unsafe {
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return;
        }
        let r = CreateRoundRectRgn(
            0,
            0,
            rect.right - rect.left + 1,
            rect.bottom - rect.top + 1,
            d,
            d,
        );
        if !r.is_null() && SetWindowRgn(hwnd, r, 0) == 0 {
            DeleteObject(r);
        }
    }
}

struct Panel {
    transient: bool,
    focus: FocusHandle,
    previous: Option<FocusHandle>,
    parent: Option<(Vec<Item>, usize)>,
    rows: Vec<Item>,
    colors: Colors,
    motion: Motion,
    anchor: Anchor,
    active: Option<usize>,
    scroll: ScrollHandle,
}
#[derive(Default)]
struct Hosts(HashMap<WindowId, Entity<Panel>>);
impl Global for Hosts {}
pub(crate) fn layer(w: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    if cx.try_global::<Hosts>().is_none() {
        cx.set_global(Hosts::default());
        cx.on_window_closed(|cx, id| {
            cx.global_mut::<Hosts>().0.remove(&id);
        })
        .detach();
    }
    let id = w.window_handle().window_id();
    if let Some(host) = cx.global::<Hosts>().0.get(&id) {
        return host.clone();
    }
    let host = cx.new(|cx| {
        cx.observe_window_activation(w, |p: &mut Panel, w, cx| {
            if !w.is_window_active() {
                p.close(w, cx);
            }
        })
        .detach();
        Panel {
            transient: false,
            focus: cx.focus_handle(),
            previous: None,
            parent: None,
            rows: vec![],
            colors: Colors {
                paper: 0,
                text: 0,
                sub: 0,
                hover: 0,
                accent: 0,
                border: 0,
                danger: 0,
            },
            motion: Motion::default(),
            anchor: Anchor::Pointer(Point::default()),
            active: None,
            scroll: ScrollHandle::new(),
        }
    });
    cx.global_mut::<Hosts>().0.insert(id, host.clone());
    host
}
pub(crate) fn active(w: &Window, cx: &App) -> bool {
    cx.try_global::<Hosts>()
        .and_then(|h| h.0.get(&w.window_handle().window_id()))
        .is_some_and(|panel| panel.read(cx).motion.target())
}
pub(crate) fn open(
    anchor: impl Into<Anchor>,
    rows: Vec<Item>,
    colors: Colors,
    w: &mut Window,
    cx: &mut App,
) {
    if rows.is_empty() {
        return;
    }
    let Some(host) = cx
        .try_global::<Hosts>()
        .and_then(|h| h.0.get(&w.window_handle().window_id()))
        .cloned()
    else {
        return;
    };
    host.update(cx, |p, cx| {
        if !p.focus.is_focused(w) {
            p.previous = w.focused(cx);
        }
        p.rows = rows;
        p.parent = None;
        p.colors = colors;
        p.anchor = anchor.into();
        p.active = None;
        p.scroll.set_offset(Point::default());
        p.motion.set(true);
        p.focus.focus(w, cx);
        cx.notify();
    });
}
impl Panel {
    fn close(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.motion.target() {
            return;
        }
        self.motion.set(false);
        if self.focus.is_focused(w) {
            if let Some(focus) = self.previous.take() {
                focus.focus(w, cx);
            } else {
                w.blur(cx);
            }
        }
        cx.notify();
    }
    fn choose(&mut self, n: usize, w: &mut Window, cx: &mut Context<Self>) {
        if !self.motion.target() {
            return;
        }
        let Some(row) = self.rows.get(n) else {
            return;
        };
        if !row.children.is_empty() {
            let children = row.children.clone();
            self.parent = Some((std::mem::replace(&mut self.rows, children), n));
            self.active = Some(0);
            self.scroll.set_offset(Point::default());
            cx.notify();
            return;
        }
        let hit = row.hit.clone();
        self.close(w, cx);
        // Re-enter after this entity is released. A selection may open a
        // second menu or replace the current window content.
        w.defer(cx, move |w, cx| hit(w, cx));
    }
    fn back(&mut self, cx: &mut Context<Self>) {
        if let Some((items, n)) = self.parent.take() {
            self.rows = items;
            self.active = Some(n);
            self.scroll.scroll_to_item(n);
            cx.notify();
        }
    }
    fn keyboard(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let count = self.rows.len();
        if count == 0 {
            return;
        }
        cx.stop_propagation();
        w.prevent_default();
        let n = match e.keystroke.key.as_str() {
            "left" | "escape" if self.parent.is_some() => return self.back(cx),
            "right"
                if self
                    .active
                    .is_some_and(|n| !self.rows[n].children.is_empty()) =>
            {
                return self.choose(self.active.unwrap(), w, cx);
            }
            "escape" | "tab" => return self.close(w, cx),
            "enter" | "space" => return self.choose(self.active.unwrap_or(0), w, cx),
            "up" => self.active.map_or(count - 1, |n| (n + count - 1) % count),
            "down" => self.active.map_or(0, |n| (n + 1) % count),
            "home" => 0,
            "end" => count - 1,
            _ => return,
        };
        self.active = Some(n);
        self.scroll.scroll_to_item(n);
        cx.notify();
    }
}
impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let level = self.motion.frame(w, cx);
        if !self.motion.target() && !self.motion.running() {
            if self.transient && !self.rows.is_empty() {
                w.defer(cx, |w, _| w.remove_window());
            }
            self.rows.clear();
            self.parent = None;
            self.previous = None;
        }
        let root = if self.transient {
            use gpui_kit::component::ActiveTheme;
            div()
                .size_full()
                .relative()
                .font_family(cx.theme().font_family.clone())
        } else {
            div().absolute().inset_0()
        };
        if self.rows.is_empty() {
            return root;
        }
        let c = self.colors;
        let screen = w.viewport_size();
        let (width, padding) = measure(&self.rows);
        let extra = padding + if self.parent.is_some() { 34. } else { 0. };
        let line_height = if let Anchor::Control(r, _) = self.anchor
            && self
                .rows
                .first()
                .is_some_and(|row| row.id.starts_with("sort-choice-"))
        {
            let room = (screen.height - r.bottom()).max(r.top()) - px(14.);
            ((f32::from(room) - extra) / self.rows.len() as f32).clamp(18., 35.)
        } else {
            35.
        };
        let (bounds, above) = if self.transient {
            (Bounds::new(Point::default(), screen), false)
        } else {
            placement(
                self.anchor,
                screen,
                size(width, px(extra + self.rows.len() as f32 * line_height)),
            )
        };
        let delta = if self.transient {
            0.
        } else if above {
            2.
        } else {
            -2.
        };
        let mut panel = div()
            .absolute()
            .left(bounds.left())
            .top(bounds.top() + px(delta * (1. - level)))
            .w(bounds.size.width)
            .h(bounds.size.height)
            .id("popup-list")
            .debug_selector(|| "popup-list".into())
            .track_focus(&self.focus)
            .role(Role::Menu)
            .flex()
            .flex_col()
            .p(px(6.))
            .bg(rgb(c.paper))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .opacity(level)
            .text_size(px(14.))
            .text_color(rgb(c.text));
        if !self.transient {
            panel = panel
                .rounded(px(12.))
                .border_1()
                .border_color(rgb(c.border))
                .shadow_lg();
        } else {
            // Give the flyout its own edge even on a white window or taskbar.
            // Match the native clipping radius. The menu already reserves 1px.
            panel = panel
                .rounded(px(10.))
                .border_1()
                .border_color(rgba((c.text << 8) | 0x64));
        }
        if self.motion.target() {
            panel = panel
                .occlude()
                .on_mouse_down_out(cx.listener(|p, _, w, cx| p.close(w, cx)))
                .on_key_down(cx.listener(Self::keyboard));
        }
        if self.parent.is_some() {
            panel = panel.child(
                div()
                    .id("menu-back")
                    .cursor_pointer()
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .px(px(10.))
                    .flex_shrink_0()
                    .child(
                        svg()
                            .path("icons/chevron-left.svg")
                            .size(px(16.))
                            .text_color(rgb(c.sub)),
                    )
                    .child(tr("返回"))
                    .on_click(cx.listener(|p, _, _, cx| p.back(cx))),
            );
        }
        for (n, item) in self.rows.iter().enumerate() {
            let fg = if item.danger {
                c.danger
            } else if item.checked {
                c.accent
            } else {
                c.text
            };
            let color = if item.danger || item.checked {
                fg
            } else {
                c.sub
            };
            let id = item.id.clone();
            let mut line = div()
                .control_id(id.clone())
                .role(Role::MenuItem)
                .aria_label(item.label.clone())
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(10.))
                .h(px(line_height))
                .flex_shrink_0()
                .rounded(px(7.))
                .text_color(rgb(fg))
                .child(
                    svg()
                        .path(format!("icons/{}.svg", item.icon))
                        .size(px(16.))
                        .flex_shrink_0()
                        .text_color(rgb(color)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(item.label.clone()),
                );
            if !item.children.is_empty() {
                line = line.child(
                    svg()
                        .path("icons/chevron-right.svg")
                        .size(px(15.))
                        .text_color(rgb(c.sub)),
                );
            }
            if item.checked {
                line = line.child(
                    svg()
                        .path("icons/check.svg")
                        .size(px(15.))
                        .text_color(rgb(c.accent)),
                );
            }
            if let Some(hint) = &item.hint {
                line = line.child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(c.sub))
                        .child(hint.clone()),
                );
            }
            if self.active == Some(n) {
                line = line.bg(rgb(c.hover));
            }
            if self.motion.target() {
                line = line
                    .cursor_pointer()
                    .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .on_mouse_move(cx.listener(move |p, _, _, cx| {
                        if p.active != Some(n) {
                            p.active = Some(n);
                            cx.notify();
                        }
                    }))
                    .on_hover(cx.listener(move |p, on: &bool, w, cx| {
                        if !*on && p.active == Some(n) {
                            p.active = None;
                            cx.notify();
                        }
                        w.refresh();
                    }))
                    .on_click(cx.listener(move |p, _, w, cx| p.choose(n, w, cx)));
            }
            let mut slot = div().flex().flex_col().flex_shrink_0();
            if item.divider {
                slot = slot.child(div().mx(px(7.)).my(px(3.)).h(px(1.)).bg(rgb(c.border)));
            }
            panel = panel.child(slot.child(line));
        }
        root.child(deferred(panel).with_priority(gpui_kit::base::POPUP_PRIORITY))
    }
}

// Keep the input engine's selection, IME, mask and read-only rules. Its
// callback runs while handling the click, so inspect the state on defer.
pub(crate) fn field(state: &Entity<input::InputState>) -> input::Input {
    let field = state.downgrade();
    input::Input::new(state).context_menu(move |empty, w, cx| {
        let at = w.mouse_position();
        let weak = field.clone();
        w.defer(cx, move |w, cx| {
            let Some(field) = weak.upgrade() else {
                return;
            };
            let caps = field.read(cx).context_menu_capabilities();
            if caps.is_disabled() {
                return;
            }
            let editable = !caps.is_readonly();
            let can_copy = caps.is_copyable() && !caps.is_masked();
            let c = &gpui_kit::component::Theme::global(cx).colors;
            let tone = |c: Hsla| u32::from(c.to_rgb()) >> 8;
            let colors = Colors {
                paper: tone(c.popover),
                text: tone(c.foreground),
                sub: tone(c.muted_foreground),
                accent: tone(c.primary),
                hover: tone(c.accent),
                border: tone(c.border),
                danger: tone(c.danger),
            };
            let mut rows = vec![];
            type EditCommand = (
                &'static str,
                &'static str,
                &'static str,
                &'static str,
                bool,
                Box<dyn gpui_kit::Action>,
            );
            let commands: [EditCommand; 4] = [
                (
                    "cut",
                    "scissors",
                    tr("剪切"),
                    "X",
                    editable && can_copy,
                    Box::new(input::Cut),
                ),
                (
                    "copy",
                    "copy",
                    tr("复制"),
                    "C",
                    can_copy,
                    Box::new(input::Copy),
                ),
                (
                    "paste",
                    "clipboard",
                    tr("粘贴"),
                    "V",
                    editable,
                    Box::new(input::Paste),
                ),
                (
                    "all",
                    "square",
                    tr("全选"),
                    "A",
                    true,
                    Box::new(input::SelectAll),
                ),
            ];
            for (id, icon, label, key, enabled, action) in commands {
                if !enabled {
                    continue;
                }
                let target = weak.clone();
                let mut row = Item::new(format!("field-{id}"), icon, label, move |w, cx| {
                    if let Some(input) = target.upgrade() {
                        input.focus_handle(cx).focus(w, cx);
                        w.dispatch_action(action.boxed_clone(), cx);
                    }
                })
                .hint(format!(
                    "{} + {key}",
                    if cfg!(target_os = "macos") {
                        "Cmd"
                    } else {
                        "Ctrl"
                    }
                ));
                if id == "all" && !rows.is_empty() {
                    row = row.separate();
                }
                rows.push(row);
            }
            open(at, rows, colors, w, cx);
        });
        empty
    })
}

#[cfg(test)]
mod tests;
