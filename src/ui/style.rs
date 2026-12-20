use super::font;
use crate::domain::appearance::{Ink, blend};
use gpui_kit::{
    component::{Theme, ThemeMode, tooltip::Tooltip},
    *,
};

// Include only paths used by this app and the GPUI Kit controls it renders.
// The title bar, context menus and input widgets also reference icons.
gpui_kit::assets::icon_assets!(
    pub Icons,
    [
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
        RefreshCw,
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
        X,
        ZoomIn,
        ZoomOut,
    ]
);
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
    Theme::update(cx, |theme| {
        theme.font_family = font::FAMILY.into();
        theme.mono_font_family = font::FAMILY.into();
        let c = &mut theme.colors;
        c.title_bar = rgb(i.paper).into();
        c.title_bar_border = rgb(i.border).into();
        c.primary = rgb(i.accent).into();
        c.primary_foreground = rgb(i.inverse()).into();
        c.ring = rgb(i.accent).into();
        c.foreground = rgb(i.text).into();
        c.background = rgb(i.paper).into();
        c.border = rgb(i.border).into();
        c.tab_foreground = rgb(i.sub).into();
        c.tab_active_foreground = rgb(i.accent).into();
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
pub fn hit(id: impl Into<SharedString>, i: Ink) -> Stateful<Div> {
    interactive(id, i.hover())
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
    let hint = hint.into();
    hit(id, i)
        .size(px(30.))
        .aria_label(hint.clone())
        .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
        .child(icon(glyph, 16., i.sub))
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
    .h(px(35.))
    .gap(px(7.))
    .text_size(px(15.))
    .text_color(rgb(fg))
    .border_1()
    .border_color(rgb(if primary { i.accent } else { i.border }))
    .bg(rgb(if primary { i.accent } else { i.paper }));
    if !glyph.is_empty() {
        view = view.child(icon(glyph, 15., fg));
    }
    view.child(text.into())
}
pub fn pill(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    i: Ink,
    on: bool,
) -> Stateful<Div> {
    let fg = if on { i.highlight() } else { i.sub };
    let mut d = hit(id, i)
        .h(px(30.))
        .px(px(11.))
        .text_size(px(14.))
        .text_color(rgb(fg));
    if on {
        d = d.bg(rgb(i.tint())).font_weight(FontWeight::SEMIBOLD);
    }
    d.child(text.into())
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
