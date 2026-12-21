// Frame sampling is restricted to the isolated GPU screenshot run. Use
// discrete event times even when a software renderer is slower than 60 Hz.
thread_local! {
    pub(super) static TIME:std::cell::Cell<Option<Duration>>=const {std::cell::Cell::new(None)};
}
use super::*;
pub(in crate::ui) fn rapid_switch(
    view: &Entity<Room>,
    out: &std::path::Path,
    w: &mut Window,
    cx: &mut App,
    mut press: impl FnMut(&mut Window, &mut App),
) {
    assert!(!w.is_visible() && !w.is_window_active());
    let reduced = cx.reduce_motion();
    cx.set_reduce_motion(false);
    let sample = |ms, w: &mut Window, cx: &mut App| {
        TIME.set(Some(Duration::from_millis(ms)));
        w.draw(cx).clear(cx);
        w.render_to_image().unwrap()
    };
    let changed = |before: &image::RgbaImage, after: &image::RgbaImage| {
        assert_eq!(before.dimensions(), after.dimensions());
        let n = before
            .pixels()
            .zip(after.pixels())
            .filter(|(a, b)| (0..3).any(|c| a.0[c].abs_diff(b.0[c]) > 6))
            .count();
        n as f32 / (before.width() * before.height()) as f32
    };
    // The hidden window inherits an arbitrary cursor location. Match hover
    // state across comparisons, even if the cursor began above a large row.
    let rest = point(px(1.), px(1.));
    w.simulate_mouse_move(rest, cx);
    let original = view.read(cx).ink(w, cx);
    let initial = sample(0, w, cx);
    let mut frames = Vec::new();
    for (n, ms) in [86, 38, 69, 59].into_iter().enumerate() {
        let before = w.render_to_image().unwrap();
        press(w, cx);
        let start = sample(0, w, cx);
        let reveal = view
            .read(cx)
            .reveal
            .as_ref()
            .expect("title action did not start the wave");
        assert_eq!(reveal.inward, n % 2 == 1);
        if n == 0 {
            assert_eq!(reveal.duration, DURATION);
        } else {
            assert!(reveal.duration <= INTERRUPT);
        }
        // DirectX does not implement the optional atlas contains() probe.
        // A weak reference also detects closures that retain obsolete frames.
        frames.push(Arc::downgrade(reveal.previous.as_ref().unwrap()));
        let midway = sample(ms, w, cx);
        let seam = changed(&before, &start);
        let moved = changed(&before, &midway);
        eprintln!("switch {n} frame discontinuity {seam:.4}, revealed {moved:.4}");
        if n < 2 {
            midway
                .save(out.join(format!("wave-frame-{n}.png")))
                .unwrap();
        }
        assert!(seam < 0.01, "new wave skipped visible content: {seam}");
        if n == 0 {
            assert!((0.05..0.9).contains(&moved));
        }
    }
    w.simulate_mouse_move(rest, cx);
    let end = sample(520, w, cx);
    assert!(
        view.read(cx).ink(w, cx) == original,
        "theme did not return to the original colors"
    );
    assert!(view.read(cx).reveal.is_none());
    let drift = changed(&initial, &end);
    eprintln!("theme after four interruptions: {drift:.5} changed");
    if drift >= 0.01 {
        initial.save(out.join("wave-before.png")).unwrap();
        end.save(out.join("wave-after.png")).unwrap();
        panic!("wrong final theme: {drift:.5}");
    }
    w.draw(cx).clear(cx);
    for frame in frames {
        assert!(frame.upgrade().is_none(), "held previous wave texture");
    }
    // Both directions may be requested in the same display interval.
    // Nothing was revealed yet, so there should be no flash or extra texture.
    press(w, cx);
    press(w, cx);
    let paired = sample(0, w, cx);
    assert!(view.read(cx).reveal.is_none() && view.read(cx).ink(w, cx) == original);
    assert!(
        changed(&initial, &paired) < 0.01,
        "flash on an immediate double toggle"
    );
    let before = sample(0, w, cx);
    press(w, cx);
    view.update(cx, |v, cx| v.dissolve(w, cx));
    let midway = sample(60, w, cx);
    let after = sample(280, w, cx);
    assert!(
        changed(&before, &midway) > 0.60 && changed(&midway, &after) > 0.60,
        "missing palette crossfade"
    );
    cx.set_reduce_motion(true);
    press(w, cx);
    assert!(view.read(cx).reveal.is_none());
    TIME.set(None);
    cx.set_reduce_motion(reduced);
    w.draw(cx).clear(cx);
    assert!(!w.is_visible() && !w.is_window_active());
}
