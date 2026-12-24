use super::font;
use crate::domain::appearance::{Ink, blend};
mod number;
pub(crate) use number::number;
mod segments;
pub(crate) use segments::{SEGMENT_GAP, SEGMENT_INSET, segments};
mod caption;
pub(crate) mod resize;
use crate::ui::popup::MenuHint as _;
pub(crate) use caption::DesktopTitleBar;
use gpui_kit::{
    component::{Theme, ThemeMode, tooltip::Tooltip},
    *,
};

// Include only paths used by this app and the GPUI Kit controls it renders.
// The title bar, context menus and input widgets also reference icons.
gpui_kit::assets::icon_assets!(
    pub Icons,
    [
        Undo, Redo, Heading, ListOrdered, ArrowUpDown, Scissors, Clipboard,
        ArrowDown,
        ArrowDownWideNarrow,
        ArrowLeft,
        ArrowRight,
        ArrowUp,
        Asterisk,
        Bold,
        BookOpen,
        CaseSensitive,
        Check,
        ChevronDown,
        ChevronLeft,
        ChevronRight,
        ChevronUp,
        Close,
        Code,
        Columns2,
        Copy,
        Delete,
        Download,
        Eraser,
        ExternalLink,
        Eye,
        EyeOff,
        File,
        FileClock,
        FilePlus,
        Files,
        FileText,
        FileType,
        Folder,
        FolderInput,
        FolderOpen,
        FolderPlus,
        GripVertical,
        HardDrive,
        Layers,
        Database,
        Image,
        ImagePlus,
        Images,
        Info,
        Italic,
        Keyboard,
        Languages,
        LayoutGrid,
        Link,
        List,
        ListChecks,
        Loader,
        Maximize2,
        Minus,
        Monitor,
        Moon,
        Palette,
        PanelLeftClose,
        PanelLeftOpen,
        Pencil,
        Pin,
        PinOff,
        Plus,
        Power,
        Quote,
        Puzzle, RefreshCw,
        Replace,
        RotateCcw,
        RotateCw,
        Save,
        ScanSearch,
        Search,
        Settings,
        Settings2,
        Square,
        SquareCode,
        SquarePen,
        StickyNote,
        Strikethrough,
        Sun,
        Trash,
        Type,
        Unlink,
        Upload,
        WholeWord,
        WindowClose,
        WindowMaximize,
        WindowMinimize,
        WindowRestore,
        CircleAlert,
        X,
        ZoomIn,
        ZoomOut,
    ]
);
impl Ink {
    pub(crate) fn menu(self) -> super::popup::Colors {
        super::popup::Colors {
            paper: self.paper,
            text: self.text,
            sub: self.sub,
            hover: self.tint(),
            accent: self.highlight(),
            border: self.border,
            danger: self.danger(),
        }
    }
}
pub fn system_dark(w: &Window) -> bool {
    matches!(
        w.appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}
struct Applied(Ink, bool);
impl Global for Applied {}

pub fn apply(i: Ink, dark: bool, cx: &mut App) {
    // Component themes are global. Several open stickies may receive the same
    // change, but only one needs to update the palette and refresh windows.
    let switch = !cx.has_global::<Theme>() || Theme::global(cx).is_dark() != dark;
    if !switch
        && cx
            .try_global::<Applied>()
            .is_some_and(|a| (a.0, a.1) == (i, dark))
    {
        return;
    }
    if switch {
        Theme::change(
            if dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            None,
            cx,
        );
    }
    cx.set_global(Applied(i, dark));
    cx.set_global(i.menu());
    let family = font::family(cx);
    Theme::update(cx, |theme| {
        theme.font_family = family.into();
        theme.mono_font_family = family.into();
        let (paper, bg, fg, sub, border, accent, tint, on) = (
            i.paper,
            i.bg,
            i.text,
            i.sub,
            i.border,
            i.accent,
            i.tint(),
            i.inverse(),
        );

        let c = &mut theme.colors;
        let surface = rgb(paper).into();
        let base = rgb(bg).into();
        let text = rgb(fg).into();
        let edge = rgb(border).into();
        let action = rgb(accent).into();
        let label = rgb(on).into();
        let highlight = rgb(tint).into();
        let quiet = rgb(sub).into();
        let hover = rgb(blend(paper, accent, 7)).into();
        c.title_bar = surface;
        c.title_bar_border = edge;
        c.window_border = edge;
        c.primary = action;
        c.primary_foreground = label;
        c.ring = action;
        c.caret = action;
        c.background = surface;
        c.foreground = text;
        c.border = edge;
        c.input = edge;
        c.tab = base;
        c.tab_bar = base;
        c.tab_active = surface;
        c.tab_foreground = quiet;
        c.tab_bar_segmented = base;
        c.tab_active_foreground = action;
        c.accent = highlight;
        c.accent_foreground = action;
        c.muted = base;
        c.muted_foreground = quiet;
        c.secondary = base;
        c.secondary_foreground = text;
        c.secondary_active = highlight;
        c.secondary_hover = hover;
        c.button = surface;
        c.button_foreground = text;
        c.button_hover = hover;
        c.button_active = highlight;
        c.button_primary = action;
        c.button_primary_foreground = label;
        c.button_primary_hover = rgb(blend(accent, on, 8)).into();
        c.button_primary_active = rgb(blend(accent, fg, 13)).into();
        c.button_secondary = base;
        c.button_secondary_hover = hover;
        c.button_secondary_active = highlight;
        c.button_secondary_foreground = text;
        c.popover = surface;
        c.popover_foreground = text;
        c.group_box = surface;
        c.group_box_foreground = text;
        c.list = surface;
        c.list_head = base;
        c.list_hover = hover;
        c.list_active = highlight;
        c.list_active_border = edge;
        c.list_highlight_foreground = action;
        c.sidebar = base;
        c.sidebar_border = edge;
        c.sidebar_foreground = text;
        c.sidebar_accent = highlight;
        c.sidebar_accent_foreground = action;
        c.progress_bar = action;
        c.slider_bar = action;
        c.slider_thumb = action;
        c.scrollbar_thumb = rgb(blend(paper, sub, 48)).into();
        c.scrollbar_thumb_hover = quiet;
        c.selection = rgb(accent).opacity(0.22).into();
    });
}
pub fn row() -> Div {
    div().flex().flex_row().items_center()
}
pub fn col() -> Div {
    div().flex().flex_col()
}
pub fn grow() -> Div {
    div().flex_1().min_w_0().min_h_0()
}
pub fn label(s: impl Into<SharedString>, n: f32, c: u32) -> Div {
    div().text_size(px(n)).text_color(rgb(c)).child(s.into())
}
pub fn strong(s: impl Into<SharedString>, n: f32, c: u32) -> Div {
    label(s, n, c).font_weight(FontWeight::SEMIBOLD)
}
pub fn icon(s: &str, n: f32, c: u32) -> Svg {
    #[cfg(any(test, all(feature = "qa", debug_assertions)))]
    assert!(
        Icons
            .load(&format!("icons/{s}.svg"))
            .is_ok_and(|data| data.is_some()),
        "Missing UI icon {s}"
    );
    svg()
        .path(format!("icons/{s}.svg"))
        .size(px(n))
        .flex_shrink_0()
        .text_color(rgb(c))
}
pub fn brand(i: Ink, n: f32) -> Div {
    row()
        .size(px(n))
        .flex_shrink_0()
        .rounded(px(n * 0.29))
        .bg(rgb(i.accent))
        .justify_center()
        // Folded page and leaf from the packaged icon. A monochrome SVG
        // shares the toolbar atlas instead of allocating a color texture.
        .child(svg().size(px(n)).text_color(rgb(i.inverse())).data(
            br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
            <path fill-rule="evenodd" d="M30 19H59V36Q59 39 62 39H77V75Q77 81 71 81H29Q23 81 23 75V25Q23 19 30 19Z
            M33 39H58V43H33Z M33 48H50V52H33Z M43 73Q42 48 68 48Q68 73 43 73Z"/>
            <path opacity=".65" d="M63 20L77 35H63Z"/></svg>"#,
        ))
}
pub trait ControlId {
    fn control_id(self, id: impl Into<SharedString>) -> Stateful<Div>;
}
impl ControlId for Div {
    fn control_id(self, id: impl Into<SharedString>) -> Stateful<Div> {
        let id = id.into();
        let control = self.id(id.clone());
        #[cfg(any(test, all(feature = "qa", debug_assertions)))]
        let control = super::positions::measure(control, id.clone());
        control.debug_selector(|| id.to_string())
    }
}
pub fn hit(id: impl Into<SharedString>, _i: Ink) -> Stateful<Div> {
    row()
        .control_id(id)
        .role(Role::Button)
        .cursor_pointer()
        .flex_shrink_0()
        .justify_center()
        .rounded(px(7.))
}
fn interactive(id: impl Into<SharedString>, hover: u32) -> Stateful<Div> {
    row()
        .control_id(id)
        .role(Role::Button)
        .cursor_pointer()
        .flex_shrink_0()
        .justify_center()
        .rounded(px(7.))
        .hover(move |s| s.bg(rgb(hover)))
}
pub fn tool(
    id: impl Into<SharedString>,
    glyph: &str,
    hint: impl Into<SharedString>,
    i: Ink,
) -> Stateful<Div> {
    tool_with_hover(id, glyph, hint, i, i.highlight())
}

pub fn tool_with_hover(
    id: impl Into<SharedString>,
    glyph: &str,
    hint: impl Into<SharedString>,
    i: Ink,
    hover: u32,
) -> Stateful<Div> {
    let hint = hint.into();
    let id = id.into();
    hit(id.clone(), i)
        .group(id.clone())
        .size(px(30.))
        .hover(move |s| s.bg(rgba((hover << 8) | 0x1a)))
        .active(move |s| s.bg(rgba((hover << 8) | 0x2b)))
        .aria_label(hint.clone())
        .menu_hint(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
        .child(icon(glyph, 16., i.sub).group_hover(id, move |s| s.text_color(rgb(hover))))
}
pub fn button(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    glyph: &str,
    i: Ink,
    primary: bool,
) -> Stateful<Div> {
    let fg = if primary { i.inverse() } else { i.text };
    let mut view = interactive(
        id,
        if primary {
            blend(i.accent, fg, 12)
        } else {
            i.hover()
        },
    )
    .px(px(13.))
    .h(px(34.))
    .font_weight(FontWeight::SEMIBOLD)
    .gap(px(7.))
    .text_size(px(13.))
    .text_color(rgb(fg))
    .border_1()
    .border_color(rgb(if primary { i.accent } else { i.border }))
    .bg(rgb(if primary { i.accent } else { i.paper }));
    if !glyph.is_empty() {
        view = view.child(icon(glyph, 15., fg));
    }
    view.child(text.into())
}
pub fn danger_button(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    glyph: &str,
    i: Ink,
) -> Stateful<Div> {
    let red = i.danger();
    button(
        id,
        text,
        glyph,
        Ink {
            text: red,
            accent: red,
            border: blend(i.paper, red, 38),
            ..i
        },
        false,
    )
}
pub(super) fn segment_feedback(i: Ink) -> segments::Feedback {
    segments::Feedback::new(i.accent, i.text, i.paper)
}

pub fn segment_label(
    id: impl Into<SharedString>,
    name: &'static str,
    i: Ink,
    active: bool,
) -> Stateful<Div> {
    let fg = if active { i.inverse() } else { i.text };
    hit(id, i)
        .h(px(30.))
        .px(px(12.))
        .aria_label(name)
        .text_color(rgb(fg))
        .text_size(px(14.))
        .child(div().min_w_0().truncate().child(name))
}
pub fn pill(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    i: Ink,
    on: bool,
) -> Stateful<Div> {
    let fg = if on { i.inverse() } else { i.text };
    let bg = if on { i.accent } else { i.paper };
    hit(id, i)
        .border_1()
        .border_color(rgb(if on {
            i.accent
        } else {
            blend(i.paper, i.sub, 36)
        }))
        .hover(move |s| {
            s.border_color(rgb(i.accent))
                .bg(rgb(blend(bg, if on { fg } else { i.accent }, 9)))
        })
        .h(px(30.))
        .px(px(11.))
        .text_size(px(14.))
        .text_color(rgb(fg))
        .bg(rgb(bg))
        .font_weight(if on {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .child(text.into())
}
pub fn switch(on: bool, i: Ink) -> Div {
    let mut d = row()
        .w(px(36.))
        .h(px(21.))
        .rounded_full()
        .px(px(3.))
        .bg(rgb(if on {
            i.accent
        } else {
            blend(i.sub, i.paper, 52)
        }));
    if on {
        d = d.justify_end();
    }
    d.child(
        div()
            .size(px(15.))
            .rounded_full()
            .bg(rgb(if on { i.inverse() } else { 0xffffff })),
    )
}
pub fn panel(i: Ink) -> Div {
    col()
        .p(px(17.))
        .gap(px(14.))
        .bg(rgb(i.paper))
        .border_1()
        .border_color(rgb(i.border))
        .rounded(px(12.))
        .flex_shrink_0()
}

pub const RAIL: f32 = 13.;
pub const MIN_THUMB: f32 = 34.;

/// The kit hides this rail when all items fit. Leave a wider hit target than
/// the resting thumb, and use the palette of this particular window.
pub fn with_bar<E: InteractiveElement + ParentElement>(
    parent: E,
    id: &'static str,
    handle: &(impl component::scroll::ScrollbarHandle + Clone),
    i: Ink,
) -> E {
    use component::scroll::{Scrollbar, ScrollbarAxis, ScrollbarMode};
    let bar = Scrollbar::vertical(handle)
        .id("vertical")
        .mode(ScrollbarMode::Always)
        .viewport_from_layout()
        .max_fps(60)
        .styles(|styles| {
            styles
                .track(|s| {
                    s.width(px(RAIL))
                        .bg(transparent_black())
                        .border_color(transparent_black())
                })
                .track_hover(|s| {
                    s.width(px(RAIL))
                        .bg(rgb(i.sub).opacity(0.08).into())
                        .border_color(transparent_black())
                })
                .track_active(|s| {
                    s.width(px(RAIL))
                        .bg(rgb(i.accent).opacity(0.09).into())
                        .border_color(transparent_black())
                })
                .thumb(|s| {
                    s.width(px(7.))
                        .inset(px(2.))
                        .radius(px(4.))
                        .min_length(px(MIN_THUMB))
                        .bg(rgb(blend(i.paper, i.sub, 55)))
                })
                .thumb_hover(|s| s.width(px(9.)).inset(px(2.)).radius(px(5.)).bg(rgb(i.sub)))
                .thumb_active(|s| {
                    s.width(px(9.))
                        .inset(px(2.))
                        .radius(px(5.))
                        .bg(rgb(i.accent))
                })
        });
    Scrollbar::bind_scroll_parent(
        parent,
        std::rc::Rc::new(handle.clone()),
        ScrollbarAxis::Vertical,
    )
    .child(div().control_id(id).absolute().inset_0().child(bar))
}
