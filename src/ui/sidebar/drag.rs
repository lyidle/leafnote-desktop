//! One drag model for the main library and sticky picker. Compute the action
//! again at mouse-up so pressing or releasing the modifier mid-drag works.
use super::*;
use gpui_kit::base::ElementExt;
use std::rc::Rc;

#[derive(Clone)]
struct LibraryDrag {
    path: PathBuf,
    slot: usize,
    options: BrowserOptions,
    ink: Ink,
    state: Rc<Feedback>,
}

#[derive(Default)]
struct Feedback {
    scrolling: Cell<bool>,
}

// Run a frame only while a specific drag is held in a scrollable edge.
// The weak token prevents a dropped item from keeping a window alive.
fn scroll_edge(
    handle: ScrollHandle,
    area: Bounds<Pixels>,
    token: std::rc::Weak<Feedback>,
    previous: Instant,
    w: &mut Window,
    cx: &mut App,
) {
    let Some(state) = token.upgrade() else {
        return;
    };
    state.scrolling.set(false);
    let pos = w.mouse_position();
    if !cx.has_active_drag() || !area.contains(&pos) {
        return;
    }
    let top = f32::from(pos.y - area.top());
    let bottom = f32::from(area.bottom() - pos.y);
    let edge = 26_f32.min(f32::from(area.size.height) * 0.2);
    let speed = (edge - top).max(0.) - (edge - bottom).max(0.);
    if speed == 0. {
        return;
    }
    let elapsed = previous.elapsed().as_secs_f32().clamp(1. / 240., 1. / 30.);
    let offset = handle.offset();
    let y = (offset.y + px(speed * 30. * elapsed)).clamp(-handle.max_offset().y.abs(), px(0.));
    if y == offset.y {
        return;
    }
    handle.set_offset(point(offset.x, y));
    state.scrolling.set(true);
    let now = Instant::now();
    w.on_next_frame(move |w, cx| scroll_edge(handle, area, token, now, w, cx));
    w.refresh();
}

pub(super) fn copies(options: BrowserOptions, m: Modifiers) -> bool {
    let alternate = match options.modifier {
        DragModifier::Control => m.control,
        DragModifier::Shift => m.shift,
        DragModifier::Alt => m.alt,
        #[cfg(target_os = "macos")]
        DragModifier::Command => m.platform,
    };
    options.copy_by_default ^ alternate
}

impl LibraryDrag {
    fn copies(&self, m: Modifiers) -> bool {
        copies(self.options, m)
    }
}

// GPUI already places the drag view at mouse - grab offset. Keep the
// original size and layout so the pointer stays on the part it picked up.
struct Preview {
    owner: WeakEntity<Room>,
    entry: index::Entry,
    layout: Layout,
    width: Pixels,
    item: LibraryDrag,
}
impl Render for Preview {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let i = self.item.ink;
        let item = self
            .owner
            .update(cx, |s, cx| {
                s.library_item(None, &self.entry, self.layout, i, cx)
            })
            .ok();
        div()
            .control_id("file-preview")
            .relative()
            .w(self.width)
            .h(self.layout.card_height())
            .rounded(px(9.))
            .shadow_lg()
            .bg(rgb(i.paper))
            .children(item)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(9.))
                    .border_1()
                    .border_color(rgb(i.highlight())),
            )
            .when(self.item.copies(w.modifiers()), |d| {
                d.child(
                    row()
                        .absolute()
                        .right(px(5.))
                        .top(px(-10.))
                        .gap(px(4.))
                        .px(px(7.))
                        .py(px(3.))
                        .rounded(px(8.))
                        .bg(rgb(i.highlight()))
                        .child(icon("copy", 13., i.inverse()))
                        .child(strong(tr("复制"), 12., i.inverse())),
                )
            })
    }
}

#[derive(PartialEq, Eq)]
enum Zone {
    Before,
    After,
    Inside,
    Duplicate,
    None,
}

struct Target {
    slot: usize,
    path: PathBuf,
    folder: bool,
    manual: bool,
    horizontal: bool,
    bounds: Cell<Bounds<Pixels>>,
}

impl Target {
    fn zone(&self, drag: &LibraryDrag, w: &Window) -> Zone {
        let copy = drag.copies(w.modifiers());
        if self.path == drag.path {
            return Zone::None;
        }
        if self.manual && self.path.parent() == drag.path.parent() {
            let b = self.bounds.get();
            let pos = w.mouse_position() - b.origin;
            let fraction = if self.horizontal {
                pos.x / b.size.width
            } else {
                pos.y / b.size.height
            };
            // Keep a generous folder center for filing. The two edges remain
            // insertion points for folders as well as files.
            if self.folder && (0.24..=0.76).contains(&fraction) {
                return Zone::Inside;
            }
            if !copy {
                // Crossing a file's center swaps with that slot in either
                // direction. Keep the outer edges for precise insertion.
                let before = if (0.28..=0.72).contains(&fraction) {
                    self.slot < drag.slot
                } else {
                    fraction < 0.5
                };
                return if before { Zone::Before } else { Zone::After };
            }
        }
        if self.folder {
            Zone::Inside
        } else if copy && self.path.parent() == drag.path.parent() {
            Zone::Duplicate
        } else {
            Zone::None
        }
    }
}

impl Room {
    pub(super) fn draggable(
        &self,
        item: Stateful<Div>,
        entry: &index::Entry,
        slot: usize,
        layout: Layout,
        i: Ink,
        cx: &Cx,
    ) -> Stateful<Div> {
        let cfg = &self.book.read(cx).config;
        let drag = LibraryDrag {
            slot,
            path: entry.path.clone(),
            options: cfg.browser,
            ink: i,
            state: Default::default(),
        };
        let target = Rc::new(Target {
            slot,
            path: entry.path.clone(),
            folder: entry.kind == index::Kind::Folder,
            manual: cfg.sort == Sort::Manual
                && cfg.browser.manual_drag
                && self.sidebar.result.is_none(),
            horizontal: layout.tiles,
            bounds: Default::default(),
        });
        let capture = target.clone();
        let manual = target.manual;
        let begin = self.sidebar.flip.clone();
        let project = begin.clone();
        let moving = target.clone();
        let hover = target.clone();
        let source = target.clone();
        let owner = cx.weak_entity();
        let entry = entry.clone();
        item.on_prepaint(move |bounds, _, _| capture.bounds.set(bounds))
            .on_drag(drag, move |item, _, w, cx| {
                if !item.copies(w.modifiers()) {
                    begin.borrow_mut().begin(slot);
                }
                cx.new(|_| Preview {
                    item: item.clone(),
                    layout,
                    width: source.bounds.get().size.width,
                    owner: owner.clone(),
                    entry: entry.clone(),
                })
            })
            .on_drag_move::<LibraryDrag>(move |ev, w, cx| {
                if !ev.bounds.contains(&ev.event.position) {
                    return;
                }
                let zone = moving.zone(ev.drag(cx), w);
                let mut flip = project.borrow_mut();
                let drag = ev.drag(cx);
                if drag.copies(w.modifiers()) {
                    if flip.slots().is_some() {
                        flip.clear();
                        w.refresh();
                    }
                    return;
                }
                if flip.slots().is_none() {
                    flip.begin(drag.slot);
                    w.refresh();
                }
                if manual && let Some((from, current)) = flip.slots() {
                    let dest = match zone {
                        Zone::Before | Zone::After => {
                            let pos = slot + usize::from(zone == Zone::After);
                            pos - usize::from(from < pos)
                        }
                        _ => from,
                    };
                    if dest != current {
                        flip.target(dest);
                        w.refresh();
                    }
                }
            })
            .drag_over::<LibraryDrag>(move |v, drag, w, _| {
                let zone = hover.zone(drag, w);
                let style = v.border_color(rgb(i.accent));
                match zone {
                    Zone::Inside => style.bg(rgb(i.tint())).border_2(),
                    Zone::Before | Zone::After => StyleRefinement::default(),
                    Zone::Duplicate => style.bg(rgb(i.tint())),
                    Zone::None => StyleRefinement::default(),
                }
            })
            .on_drop(cx.listener(move |s, drag: &LibraryDrag, w, cx| {
                s.sidebar.flip.borrow_mut().clear();
                let zone = target.zone(drag, w);
                match zone {
                    Zone::Inside => s.transfer(drag, &target.path, w, cx),
                    Zone::Duplicate => {
                        if let Some(folder) = drag.path.parent() {
                            s.transfer(drag, folder, w, cx)
                        }
                    }
                    Zone::Before | Zone::After => {
                        s.reorder_at(&drag.path, &target.path, zone == Zone::After, w, cx)
                    }
                    Zone::None => {}
                }
            }))
    }
    pub(super) fn parent_drop(
        &self,
        location: Stateful<Div>,
        parent: PathBuf,
        i: Ink,
        cx: &Cx,
    ) -> Stateful<Div> {
        location
            .drag_over::<LibraryDrag>(move |v, _, _, _| {
                v.bg(rgb(i.tint())).border_1().border_color(rgb(i.accent))
            })
            .on_drop(
                cx.listener(move |s, drag: &LibraryDrag, w, cx| s.transfer(drag, &parent, w, cx)),
            )
    }
    pub(super) fn directory_drop(&self, region: Div, cx: &Cx) -> Div {
        let scroll = self.sidebar.scroll.clone();
        let region = region.on_drag_move::<LibraryDrag>(move |ev, w, cx| {
            let state = &ev.drag(cx).state;
            if !state.scrolling.get() && scroll.is_scrollable() {
                let handle = scroll.0.borrow().base_handle.clone();
                scroll_edge(
                    handle,
                    ev.bounds,
                    Rc::downgrade(state),
                    Instant::now(),
                    w,
                    cx,
                );
            }
        });
        // Blank space copies into the current folder with the copy modifier.
        // Never infer a destination from a filtered search result.
        if self.sidebar.result.is_some() {
            return region;
        }
        let here = self.sidebar_folder(cx);
        region.on_drop(cx.listener(move |s, drag: &LibraryDrag, w, cx| {
            if drag.copies(w.modifiers()) || drag.path.parent() != Some(&here) {
                s.transfer(drag, &here, w, cx);
            }
        }))
    }
    fn reorder_at(&mut self, from: &Path, to: &Path, after: bool, w: &mut Window, cx: &mut Cx) {
        let cfg = &self.book.read(cx).config;
        if cfg.sort != Sort::Manual || !cfg.browser.manual_drag || self.sidebar.result.is_some() {
            return;
        }
        let items = &self.sidebar.dir.items;
        let Some(source) = items.iter().position(|e| e.path == from) else {
            return;
        };
        let Some(destination) = items.iter().position(|e| e.path == to) else {
            return;
        };
        let slot = destination + usize::from(after);
        self.drop_item(from, slot - usize::from(source < slot), cx);
        self.sidebar.dir.cursor = Some(from.to_owned());
        self.focus_list(w, cx);
        cx.notify();
    }
    fn transfer(&mut self, drag: &LibraryDrag, parent: &Path, w: &mut Window, cx: &mut Cx) {
        if self.activity.is_some() || self.dialog.is_some() || !self.sidebar.open {
            return;
        }
        self.focus_list(w, cx);
        if !drag.copies(w.modifiers()) {
            let r = self
                .book
                .update(cx, |b, cx| b.move_to(&drag.path, parent, cx));
            self.result(r, tr("已移动"), cx);
            return;
        }
        let task = self.book.update(cx, |b, cx| {
            b.copy_to(drag.path.clone(), parent.to_owned(), cx)
        });
        let task = match task {
            Ok(task) => task,
            Err(e) => return self.failure(crate::i18n::user_error(&e), cx),
        };
        self.activity = Some(tr("正在复制…").into());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |s, cx| {
                s.activity = None;
                match result {
                    Ok(path) => {
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        s.success(tf("已复制 · {0}", &[&name]), cx);
                    }
                    Err(e) => s.failure(crate::i18n::user_error(&e), cx),
                }
            });
        })
        .detach();
    }
}
