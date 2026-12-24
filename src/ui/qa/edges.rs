//! Draw the same three native edge strips as the live note and settings panel.
//! The small paper samples at the center use the default sticky profile.
use super::*;
use crate::{
    domain::{appearance::blend, settings::GripSize},
    platform::dock::Edge,
};
const WIDTH: f32 = 304.;
const HEIGHT: f32 = 164.;

#[derive(Clone, Copy)]
struct Edges([Ink; 2]);

fn desktop(i: Ink, dark: bool) -> Div {
    let GripSize { length, thickness } = GripSize::default();
    let (span, depth) = (px(length as f32), px(thickness as f32));
    let radius = depth * 0.5;
    let top = size(span, depth);
    let side = size(depth, span);
    let sample = col()
        .w(px(206.))
        .rounded(px(10.))
        .border_1()
        .border_color(rgb(i.border))
        .bg(rgb(i.paper))
        .child(
            row()
                .px(px(12.))
                .h(px(34.))
                .gap(px(8.))
                .border_b_1()
                .border_color(rgb(i.border))
                .child(brand(i, 20.))
                .child(strong("傍晚的散步", 15., i.text))
                .child(grow())
                .child(icon(if dark { "moon" } else { "sun" }, 15., i.sub))
                .child(icon("pin", 15., i.sub)),
        )
        .child(
            row()
                .px(px(14.))
                .h(px(44.))
                .gap(px(9.))
                .child(icon("square", 16., i.sub))
                .child(label("记下日落的时间", 16., i.text)),
        );
    row()
        .relative()
        .w(px(WIDTH))
        .h_full()
        .justify_center()
        .bg(rgb(i.bg))
        .child(sample)
        .child(
            docking::edge_strip(i, Edge::Top, top, radius)
                .absolute()
                .top_0()
                .left((px(WIDTH) - span) * 0.5),
        )
        .child(
            docking::edge_strip(i, Edge::Left, side, radius)
                .absolute()
                .left_0()
                .top((px(HEIGHT) - span) * 0.5),
        )
        .child(
            docking::edge_strip(i, Edge::Right, side, radius)
                .absolute()
                .right_0()
                .top((px(HEIGHT) - span) * 0.5),
        )
}

impl Render for Edges {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        row()
            .size_full()
            .font_family(font::family(cx))
            .child(desktop(self.0[0], false))
            .child(desktop(self.0[1], true))
    }
}

impl Edges {
    fn check(&self, frame: &image::RgbaImage, scale: f32) {
        let depth = GripSize::default().thickness as f32 * 0.5;
        for (region, i) in self.0.iter().enumerate() {
            let read = |x: f32, y: f32| {
                let x = ((x + WIDTH * region as f32) * scale) as u32;
                let y = (y * scale) as u32;
                u32::from_be_bytes(frame.get_pixel(x, y).0) >> 8
            };
            let (mx, my) = (WIDTH * 0.5, HEIGHT * 0.5);
            let paper = read(mx + 83., my + 18.);
            assert_eq!(paper, i.paper);
            for (x, y, dx, dy) in [
                (mx, depth, 20., 0.),
                (depth, my, 0., 20.),
                (WIDTH - depth, my, 0., 20.),
            ] {
                assert_eq!(read(x - dx, y - dy), paper);
                assert_eq!(read(x + dx, y + dy), paper);
                assert_eq!(read(x, y), blend(paper, i.sub, 64));
            }
        }
    }
}

pub(super) fn save(cx: &mut App) {
    let profile = &Settings::default().profiles[1];
    let scene = Edges([profile.colors.ink(false), profile.colors.ink(true)]);
    let bounds = Bounds::centered(None, size(px(WIDTH * 2.), px(HEIGHT)), cx);
    let win = cx.open_window(
        WindowOptions {
            show: false,
            focus: false,
            titlebar: None,
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        },
        move |_, cx| cx.new(|_| scene),
    );
    cx.spawn(async move |cx| {
        let win: AnyWindowHandle = win.await.expect("hidden edge scene").into();
        win.update(cx, |_, w, cx| {
            super::size_hidden(w, bounds.size);
            w.bounds_changed(cx);
            w.draw(cx).clear(cx);
        })
        .unwrap();
        cx.background_executor()
            .timer(Duration::from_millis(100))
            .await;
        win.update(cx, |_, w, cx| {
            w.draw(cx).clear(cx);
            let frame = w.render_to_image().unwrap();
            frame.save(super::dest().join("edges.png")).unwrap();
            scene.check(&frame, w.scale_factor());
            eprintln!("rendered edges / {} x {}", frame.width(), frame.height());
            w.remove_window();
        })
        .unwrap();
    })
    .detach();
}
