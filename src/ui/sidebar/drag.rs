//! One drag model for the main library and sticky picker. Compute the action
//! again at mouse-up so pressing or releasing the modifier mid-drag works.
use super::*;
use gpui_kit::base::ElementExt;
use std::rc::Rc;

#[derive(Clone)]
struct LibraryDrag {
    path: PathBuf,
    options: BrowserOptions,
    ink: Ink,
    state: Rc<Feedback>,
}

#[derive(Default)]
struct Feedback {
    insertion: Cell<Option<(Point<Pixels>, Modifiers)>>,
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

impl LibraryDrag {
    fn copies(&self, m: Modifiers) -> bool {
        let alternate = match self.options.modifier {
            DragModifier::Control => m.control,
            DragModifier::Shift => m.shift,
            DragModifier::Alt => m.alt,
            #[cfg(target_os = "macos")]
            DragModifier::Command => m.platform,
        };
        self.options.copy_by_default ^ alternate
    }
}

struct Preview {
    item: LibraryDrag,
    offset: Point<Pixels>,
}
impl Render for Preview {
    fn render(&mut self, w: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let i = self.item.ink;
        let (symbol, action) =
            if self.item.state.insertion.get() == Some((w.mouse_position(), w.modifiers())) {
                ("", tr("排序"))
            } else if self.item.copies(w.modifiers()) {
                ("copy", tr("复制"))
            } else {
                ("folder-input", tr("移动"))
            };
        let name = self
            .item
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        row()
            .relative()
            .left(self.offset.x + px(9.))
            .top(self.offset.y + px(11.))
            .px(px(10.))
            .py(px(6.))
            .rounded(px(7.))
            .shadow_md()
            .bg(rgb(i.paper))
            .border_1()
            .border_color(rgb(i.border))
            .gap(px(6.))
            .when(!symbol.is_empty(), |d| {
                d.child(icon(symbol, 15., i.highlight()))
            })
            .child(strong(action, 13., i.highlight()))
            .child(
                label(name.into_owned(), 14., i.text)
                    .max_w(px(166.))
                    .truncate(),
            )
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
            if !copy || drag.options.copy_by_default {
                return if fraction < 0.5 {
                    Zone::Before
                } else {
                    Zone::After
                };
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
            path: entry.path.clone(),
            options: cfg.browser,
            ink: i,
            state: Default::default(),
        };
        let target = Rc::new(Target {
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
        item.on_prepaint(move |bounds, _, _| capture.bounds.set(bounds))
            .on_drag(drag, move |item, offset, _, cx| {
                if manual {
                    begin.borrow_mut().begin(slot);
                }
                cx.new(|_| Preview {
                    item: item.clone(),
                    offset,
                })
            })
            .on_drag_move::<LibraryDrag>(move |ev, w, cx| {
                if !manual || !ev.bounds.contains(&ev.event.position) {
                    return;
                }
                let zone = moving.zone(ev.drag(cx), w);
                let mut flip = project.borrow_mut();
                if let Some((from, current)) = flip.slots() {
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
                drag.state.insertion.set(
                    matches!(zone, Zone::Before | Zone::After)
                        .then(|| (w.mouse_position(), w.modifiers())),
                );
                let style = v.border_color(rgb(i.accent));
                match zone {
                    Zone::Inside => style.bg(rgb(i.tint())).border_2(),
                    Zone::Before if hover.horizontal => style.border_l_2(),
                    Zone::After if hover.horizontal => style.border_r_2(),
                    Zone::Before => style.border_t_2(),
                    Zone::After => style.border_b_2(),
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
                        s.msg(tf("已复制 · {0}", &[&name]), cx);
                    }
                    Err(e) => s.failure(crate::i18n::user_error(&e), cx),
                }
            });
        })
        .detach();
    }
}
