//! Window-specific settings are edited through a single target. Switching a
//! target or a swatch never changes an inactive window's theme by itself.
mod about;
mod associations;
mod color;
mod hotkeys;
mod library;
mod spacing;
mod sticky;
mod storage_view;
mod transfer;
use super::*;
use crate::domain::settings::transfer::{Locations, Part, Payload};
use crate::domain::{
    appearance::{Mode, Profile},
    settings::Startup,
};
use crate::i18n::{tf, tr};
use gpui_kit::prelude::FluentBuilder;
use std::{cell::OnceCell, collections::HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    Basics,
    Theme,
    Space,
    Callouts,
    Code,
    Keys,
    Storage,
    Associations,
    Library,
    About,
}
const PAGES: [(Page, &str, &str); 10] = [
    (Page::Basics, "常规设置", "settings-2"),
    (Page::Theme, "外观设置", "palette"),
    (Page::Space, "文字与间距", "type"),
    (Page::Callouts, "提示块", "quote"),
    (Page::Code, "代码样式", "square-code"),
    (Page::Keys, "快捷键", "keyboard"),
    (Page::Storage, "存储与迁移", "hard-drive"),
    (Page::Associations, "文件关联", "link"),
    (Page::Library, "文件与拖拽", "folder"),
    (Page::About, "关于墨页", "info"),
];
fn action(
    id: impl Into<SharedString>,
    name: &'static str,
    glyph: &'static str,
    fg: u32,
    hover: u32,
) -> Stateful<Div> {
    let id = id.into();
    let mut a = row()
        .control_id(id.clone())
        .role(Role::Button)
        .aria_label(name)
        .group(id.clone())
        .cursor_pointer()
        .justify_center()
        .flex_shrink_0()
        .rounded(px(7.))
        .h(px(30.))
        .px(px(8.))
        .gap(px(5.))
        .text_size(px(12.))
        .text_color(rgb(fg))
        .border_1()
        .border_color(rgba((fg << 8) | 0x42))
        .hover(move |s| {
            s.text_color(rgb(hover))
                .border_color(rgba((hover << 8) | 0x98))
                .bg(rgba((hover << 8) | 0x0c))
        });
    if !glyph.is_empty() {
        a = a.child(icon(glyph, 14., fg).group_hover(id, move |s| s.text_color(rgb(hover))));
    }
    if !name.is_empty() {
        a = a.child(div().min_w_0().truncate().child(name));
    }
    a
}

impl Page {
    fn targeted(self) -> bool {
        matches!(
            self,
            Self::Theme | Self::Space | Self::Callouts | Self::Code
        )
    }
    fn colored(self) -> bool {
        matches!(self, Self::Callouts | Self::Code)
    }
}

pub(super) struct Preferences {
    pub(super) page: Page,
    target: usize,
    dark: bool,
    pub record: Option<Cmd>,
    pub testing: bool,
    pub matched: Option<(Cmd, bool)>,
    pub global_keys: bool,
    pub key_error: Option<(Cmd, String)>,
    picker: Option<color::Picker>,
    draft: Option<Box<color::Draft>>,
    color_group: Option<usize>,
    color_scroll: OnceCell<UniformListScrollHandle>,
    code_name: OnceCell<Entity<InputState>>,
    code_error: Option<String>,
    callout_errors: [Option<&'static str>; 2],
    callout_fields: OnceCell<[Entity<InputState>; 2]>,
    keys: OnceCell<hotkeys::Fields>,
    locations: [Option<storage_view::Draft>; 2],
    pub(super) data_confirm: FocusHandle,
    scroll: [OnceCell<ScrollHandle>; PAGES.len()],
    logs: Option<Vec<storage::maintenance::LogEntry>>,
    disk_usage: Option<storage_view::Usage>,
    disk_task: Option<Task<()>>,
    checking_db: bool,
    show_cache: bool,
    license: Option<(bool, SharedString)>,
    installed: OnceCell<bool>,
    links: associations::FileLinks,
    pub(super) storage_tab: usize,
    pending_links: Option<Vec<String>>,
    _activation: Subscription,
}
impl Preferences {
    pub fn invalidate(&mut self) {
        self.links = Default::default();
        self.picker = None;
        self.draft = None;
        self.logs = None;
        self.disk_usage = None;
        self.disk_task = None;
        self.license = None;
        self.show_cache = false;
        self.record = None;
        self.testing = false;
        self.matched = None;
        self.key_error = None;
        self.code_error = None;
        self.callout_errors = [None; 2];
    }
}
fn explanation(title: &'static str, more: impl Into<SharedString>, i: Ink) -> Div {
    col()
        .min_w_0()
        .flex_1()
        .gap(px(3.))
        .child(strong(title, 16., i.text))
        .child(label(more, 14., i.sub).line_height(px(21.)))
}
fn line(title: &'static str, more: impl Into<SharedString>, i: Ink) -> Div {
    row()
        .w_full()
        .gap(px(15.))
        .child(explanation(title, more, i))
}
fn rule(i: Ink) -> Div {
    div().w_full().h(px(1.)).flex_shrink_0().bg(rgb(i.border))
}
fn choice(id: impl Into<SharedString>, name: &'static str, i: Ink, active: bool) -> Stateful<Div> {
    pill(id, name, i, active)
        .role(Role::RadioButton)
        .aria_label(name)
        .aria_toggled(active.into())
}
// Keep drafts and search text when a cached field is shown in a new language.
fn settings_input(
    state: &Entity<InputState>,
    hint: &'static str,
    w: &mut Window,
    cx: &mut Cx,
) -> Input {
    if state.read(cx).presentation().placeholder().as_ref() != hint {
        state.update(cx, |input, cx| input.set_placeholder(hint, w, cx));
    }
    crate::ui::popup::field(state)
}
impl Room {
    pub(super) fn settings_for(&mut self, target: usize, w: &mut Window, cx: &mut Cx) {
        self.focus.focus(w, cx);
        self.preferences = Some(Preferences {
            page: if target == 1 {
                Page::Theme
            } else {
                Page::Basics
            },
            target,
            record: None,
            testing: false,
            matched: None,
            global_keys: false,
            key_error: None,
            dark: self.book.read(cx).config.profiles[target]
                .mode
                .dark(system_dark(w)),
            picker: None,
            draft: None,
            color_group: None,
            color_scroll: OnceCell::new(),
            code_name: OnceCell::new(),
            code_error: None,
            callout_errors: [None; 2],
            callout_fields: OnceCell::new(),
            keys: OnceCell::new(),
            locations: Default::default(),
            data_confirm: cx.focus_handle(),
            scroll: Default::default(),
            logs: None,
            disk_usage: None,
            checking_db: false,
            disk_task: None,
            show_cache: false,
            license: None,
            installed: OnceCell::new(),
            links: Default::default(),
            storage_tab: 0,
            pending_links: None,
            _activation: cx.observe_window_activation(w, |s, w, cx| {
                if w.is_window_active() {
                    s.refresh_links(cx);
                }
            }),
        });
        cx.notify();
    }
    fn profile(&self, target: usize, edit: impl FnOnce(&mut Profile), cx: &mut Cx) {
        self.config(|cfg| cfg.change_profile(target, edit), cx)
    }
    fn startup(&mut self, mode: Startup, cx: &mut Cx) {
        let previous = self.book.read(cx).config.startup;
        self.activity = Some(tr("正在更新登录启动项…").into());
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let exe = storage::normal_path(&std::env::current_exe()?)?;
                    platform::startup::apply(&exe, mode)?;
                    Ok::<_, anyhow::Error>(exe)
                })
                .await;
            let changed = match result {
                Err(e) => Err(e),
                Ok(exe) => {
                    let saved = this
                        .update(cx, |s, cx| {
                            s.book.update(cx, |book, cx| {
                                book.store.save_startup(&mut book.config, &exe, mode)?;
                                cx.notify();
                                Ok::<_, anyhow::Error>(())
                            })
                        })
                        .flatten();
                    if saved.is_err() {
                        let rollback = cx
                            .background_executor()
                            .spawn(async move { platform::startup::apply(&exe, previous) })
                            .await;
                        rollback
                            .map_err(|e| e.context(tr("保存设置失败，无法撤回登录项")))
                            .and(saved)
                    } else {
                        saved
                    }
                }
            };
            let _ = this.update(cx, |s, cx| {
                s.activity = None;
                s.result(changed, tr("已更新登录启动项"), cx);
            });
        })
        .detach();
        cx.notify();
    }
    fn basics(&self, i: Ink, w: &mut Window, cx: &mut Cx) -> Div {
        let cfg = &self.book.read(cx).config;
        let minimize = cfg.minimize_to_tray;
        let target = cx.weak_entity();
        let startup = chrome::startup_choices("boot", cfg.startup, i, move |mode, _, cx| {
            let _ = target.update(cx, |s, cx| s.startup(mode, cx));
        });
        let mut save_switches = row().gap(px(14.)).flex_shrink_0();
        for (slot, name) in [tr("主窗口"), tr("便签")].into_iter().enumerate() {
            let id = if slot == 0 {
                "auto-save-main"
            } else {
                "auto-save-sticky"
            };
            save_switches = save_switches.child(
                hit(id, i)
                    .role(Role::Switch)
                    .aria_label(name)
                    .aria_toggled(cfg.auto_save[slot].into())
                    .gap(px(7.))
                    .child(label(name, 14., i.text))
                    .child(switch(cfg.auto_save[slot], i))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.book.update(cx, |b, cx| {
                            b.set_auto_save(slot == 1, !b.config.auto_save[slot], cx)
                        });
                    })),
            );
        }
        let mut open = panel(i).child(strong(tr("打开笔记时"), 18., i.text));
        for (n, p) in cfg.profiles.iter().enumerate() {
            let modes = Self::view_switch(Some(n), p.view, 300., i, cx);
            open = open.child(
                row()
                    .child(label(
                        if n == 1 {
                            tr("便签")
                        } else {
                            tr("主窗口")
                        },
                        16.,
                        i.text,
                    ))
                    .child(grow())
                    .child(modes),
            );
        }
        col()
            .gap(px(16.))
            .child(
                panel(i)
                    .child(line(tr("登录时启动"), tr(Startup::DESCRIPTION), i).child(startup))
                    .child(rule(i))
                    .child(
                        line(lifecycle::setting(), lifecycle::hint(minimize), i).child(
                            hit("close-to-tray", i)
                                .child(switch(minimize == Some(true), i))
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.remember_close(minimize != Some(true), cx);
                                })),
                        ),
                    )
                    .child(rule(i))
                    .child(
                        line(
                            tr("自动保存"),
                            tr("停止输入约一秒后，将修改写回原文件。"),
                            i,
                        )
                        .child(save_switches),
                    ),
            )
            .child(sticky::edge_panel(cfg, i, w, cx))
            .child(
                panel(i)
                    .child(
                        line(
                            tr("智能配对"),
                            tr("编辑和实时预览中自动补全括号，可用标记包裹选中文本。"),
                            i,
                        )
                        .child(
                            hit("smart-pairs", i)
                                .child(switch(cfg.smart_pairs, i))
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.config(|c| c.smart_pairs = !c.smart_pairs, cx);
                                })),
                        ),
                    )
                    .child(rule(i))
                    .child(
                        line(
                            tr("允许网络图片"),
                            tr("打开后，显示图片时会向图片所在的网站发出请求。本地图片不受影响。"),
                            i,
                        )
                        .child(
                            hit("network-images", i)
                                .child(switch(cfg.allow_remote, i))
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.book.update(cx, |b, cx| {
                                        b.cache_generation += 1;
                                        b.update_config(|c| c.allow_remote = !c.allow_remote, cx);
                                    });
                                })),
                        ),
                    ),
            )
            .child(open)
    }
    fn target_header(&self, p: &Preferences, i: Ink, cx: &Cx) -> Div {
        let sync = self.book.read(cx).config.sync;
        let n = p.target;
        let mut top = row().w_full().flex_wrap().gap(px(8.));
        for (t, name) in [tr("主窗口"), tr("便签")].into_iter().enumerate() {
            top = top.child(
                pill(format!("target-{t}"), name, i, t == n).on_click(cx.listener(
                    move |s, _, w, cx| {
                        if let Some(p) = &mut s.preferences {
                            p.target = t;
                            p.dark = s.book.read(cx).config.profiles[t].mode.dark(system_dark(w));
                            p.invalidate();
                            cx.notify();
                        }
                    },
                )),
            );
        }
        top = top.child(grow());
        if !sync {
            top = top.child(
                action(
                    "copy-to-other",
                    if n == 0 {
                        tr("复制到便签")
                    } else {
                        tr("复制到主窗口")
                    },
                    "copy",
                    i.text,
                    i.highlight(),
                )
                .on_click(cx.listener(move |s, _, w, cx| {
                    s.dialog = Some(Dialog::CopyProfile(n, false));
                    s.focus.focus(w, cx);
                    cx.notify();
                })),
            );
        }
        top = top.child(
            hit("sync", i)
                .gap(px(7.))
                .h(px(32.))
                .px(px(7.))
                .child(label(tr("联动样式"), 14., i.text))
                .child(switch(sync, i))
                .on_click(cx.listener(move |s, _, w, cx| {
                    if sync {
                        s.config(|c| c.sync = false, cx);
                    } else {
                        s.dialog = Some(Dialog::CopyProfile(n, true));
                        s.focus.focus(w, cx);
                        cx.notify();
                    }
                })),
        );
        let mut header = col().gap(px(12.)).flex_shrink_0().child(top);
        if p.page.colored() {
            let mut scheme = row().gap(px(5.)).child(label(tr("正在编辑"), 14., i.sub));
            for (dark, name) in [(false, tr("浅色")), (true, tr("暗色"))] {
                scheme = scheme.child(
                    pill(format!("edit-dark-{dark}"), name, i, p.dark == dark).on_click(
                        cx.listener(move |s, _, _, cx| {
                            if let Some(p) = &mut s.preferences {
                                p.dark = dark;
                                p.invalidate();
                                cx.notify();
                            }
                        }),
                    ),
                );
            }
            header = header.child(scheme);
        }
        header
    }
    pub(super) fn settings_view(
        &mut self,
        opacity: f32,
        i: Ink,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let mut p = self.preferences.take().expect("settings open");
        let mut side = col()
            .id("settings-nav")
            .w(px(
                if i18n::tag() == "en" && w.viewport_size().width >= px(1024.) {
                    224.
                } else {
                    181.
                },
            ))
            .h_full()
            .overflow_y_scroll()
            .p(px(13.))
            .gap(px(5.))
            .flex_shrink_0()
            .bg(rgb(i.paper))
            .border_r_1()
            .border_color(rgb(i.border))
            .child(
                hit("leave-settings", i)
                    .h(px(43.))
                    .px(px(10.))
                    .justify_start()
                    .gap(px(8.))
                    .child(icon("arrow-left", 17., i.text))
                    .child(strong(tr("返回笔记"), 16., i.text))
                    .on_click(cx.listener(|s, _, w, cx| s.command(Cmd::Settings, w, cx))),
            )
            .child(div().h(px(8.)).flex_shrink_0());
        let mut title = "";
        for (page, name, glyph) in PAGES {
            let name = tr(name);
            let active = page == p.page;
            if active {
                title = name;
            }
            let text = if active { i.highlight() } else { i.text };
            let mut item = hit(format!("prefs-{page:?}"), i)
                .hover(move |s| s.bg(rgb(i.hover())))
                .justify_start()
                .h(px(40.))
                .pl(px(14.))
                .pr(px(5.))
                .gap(px(11.))
                .child(icon(glyph, 17., text))
                .child(
                    label(name, 15., text)
                        .min_w_0()
                        .flex_1()
                        .line_height(px(17.))
                        .line_clamp(2),
                )
                .on_click(cx.listener(move |s, _, w, cx| {
                    if let Some(p) = &mut s.preferences {
                        p.page = page;
                        p.invalidate();
                        if page == Page::Associations {
                            s.refresh_links(cx);
                        }
                        s.focus.focus(w, cx);
                        cx.notify();
                    }
                }));
            if active {
                item = item.bg(rgb(i.tint()));
            }
            side = side.child(item);
        }
        let mut heading = row()
            .w_full()
            .h(px(38.))
            .gap(px(9.))
            .flex_shrink_0()
            .child(strong(title, 23., i.text).min_w_0().truncate())
            .child(grow());
        if let Some(part) = p.page.part() {
            heading = heading.child(self.transfer_actions(part, p.target, i, cx));
        }
        let mut content = col()
            .opacity(opacity)
            .mx_auto()
            .w_full()
            .max_w(px(886.))
            .px(px(26.))
            .py(px(24.))
            .gap(px(17.))
            .min_w_0()
            .min_h_0()
            .h_full()
            .flex_1()
            .when(p.page != Page::Theme, |content| content.child(heading));
        if p.page.targeted() && p.page != Page::Theme {
            content = content.child(self.target_header(&p, i, cx));
        }
        if p.page == Page::Storage {
            content = content.child(self.storage_tabs(&p, cx));
        }
        let body = match p.page {
            Page::Basics => self.basics(i, w, cx),
            Page::Theme => self.theme_view(&p, i, w, cx),
            Page::Space => self.spacing(&p, i, cx),
            Page::Callouts => self.callouts(&mut p, i, w, cx),
            Page::Code => self.code_colors(&p, i, w, cx),
            Page::Keys => self.keys_page(&p, i, w, cx),
            Page::Storage => self.data_settings(&mut p, i, w, cx),
            Page::Associations => self.file_links(&p.links, i, cx),
            Page::Library => self.library_settings(i, cx),
            Page::About => self.about(&p, i, cx),
        };
        let page = p.page;
        self.preferences = Some(p);
        if matches!(page, Page::Keys | Page::Theme) {
            return row()
                .min_h_0()
                .flex_1()
                .bg(rgb(i.bg))
                .child(side)
                .child(content.child(body));
        }
        let scroll =
            self.preferences.as_ref().unwrap().scroll[page as usize].get_or_init(ScrollHandle::new);
        let panel = col()
            .id(SharedString::from(format!("settings-{page:?}")))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(scroll)
            .child(body.w_full().pr(px(10.)).pb(px(4.)).flex_shrink_0());
        row().min_h_0().flex_1().bg(rgb(i.bg)).child(side).child(
            content.child(with_bar(
                col()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .overflow_hidden()
                    .child(panel),
                "settings-scroll",
                scroll,
                i,
            )),
        )
    }
}

fn group_heading(name: &'static str, count: usize, i: Ink) -> Div {
    col()
        .w_full()
        .h(px(44.))
        .bg(rgb(i.paper))
        .border_x_1()
        .border_color(rgb(i.border))
        .justify_center()
        .rounded_t(px(13.))
        .border_t_1()
        .px(px(9.))
        .child(
            row()
                .px(px(13.))
                .gap(px(9.))
                .child(strong(name, 14., i.accent))
                .child(label(count.to_string(), 12., i.sub)),
        )
}

fn pinned_heading(
    offset: Pixels,
    step: Pixels,
    start: usize,
    count: usize,
    name: &'static str,
    i: Ink,
) -> Option<Div> {
    let start = step * start as f32;
    let bottom = start + step * (count.max(1) + 1) as f32;
    let h = px(44.);
    (offset > start + step - h && offset < bottom).then(|| {
        div()
            .absolute()
            .left_0()
            .right(px(RAIL))
            .top((bottom - offset - h).min(px(0.)))
            .h(h)
            .bg(rgb(i.bg))
            .block_mouse_except_scroll()
            .child(group_heading(name, count, i))
    })
}
