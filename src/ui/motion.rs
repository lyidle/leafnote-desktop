use crate::domain::settings::MotionMode;
use gpui_kit::{App, Window};
use std::time::Instant;

impl gpui_kit::Global for MotionMode {}

impl MotionMode {
    fn reduced(self, system: impl FnOnce() -> bool) -> bool {
        match self {
            Self::System => system(),
            Self::On => false,
            Self::Off => true,
        }
    }

    pub(crate) fn apply(self, cx: &mut App) {
        cx.set_global(self);
        cx.set_reduce_motion(self.reduced(system_reduced));
    }
}

// Refresh on activation (including a return from System Settings) and when a
// tray flyout opens while the main window is hidden. No per-frame polling.
pub(super) fn sync_system(cx: &mut App) {
    if cx.try_global::<MotionMode>() == Some(&MotionMode::System) {
        cx.set_reduce_motion(system_reduced());
    }
}

#[cfg(windows)]
fn system_reduced() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };
    let mut enabled = 0i32;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one Win32 BOOL synchronously.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            std::ptr::addr_of_mut!(enabled).cast(),
            0,
        )
    };
    ok != 0 && enabled == 0
}

#[cfg(target_os = "macos")]
fn system_reduced() -> bool {
    use objc2::{class, msg_send, runtime::AnyObject};
    // SAFETY: GPUI calls on the main thread. NSWorkspace owns its singleton.
    unsafe {
        let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        msg_send![workspace, accessibilityDisplayShouldReduceMotion]
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system_reduced() -> bool {
    false
}

#[test]
fn only_follow_system_reads_the_platform_setting() {
    assert_eq!(MotionMode::default(), MotionMode::On);
    assert!(!MotionMode::On.reduced(|| panic!("unexpected system read")));
    assert!(MotionMode::Off.reduced(|| panic!("unexpected system read")));
    for reduced in [false, true] {
        assert_eq!(MotionMode::System.reduced(|| reduced), reduced);
    }
}

/// Interruptions resume at the current interpolated value, including when
/// the direction changes twice between two renders.
#[derive(Default)]
pub(crate) struct Motion {
    from: f32,
    target: bool,
    start: Option<Instant>,
}
impl Motion {
    pub(crate) fn running(&self) -> bool {
        self.start.is_some()
    }
    pub(crate) fn target(&self) -> bool {
        self.target
    }
    fn sample(&self, now: Instant) -> f32 {
        let to = if self.target { 1. } else { 0. };
        let Some(start) = self.start else {
            return to;
        };
        let duration = if self.target { 0.18 } else { 0.13 };
        let p = (now.saturating_duration_since(start).as_secs_f32() / duration).min(1.);
        to + (self.from - to) * (1. - p).powi(3)
    }
    pub(crate) fn set(&mut self, on: bool) {
        if on == self.target {
            return;
        }
        let now = Instant::now();
        self.from = self.sample(now);
        self.start = Some(now);
        self.target = on;
    }
    pub(crate) fn frame(&mut self, w: &mut Window, cx: &App) -> f32 {
        let value = self.sample(Instant::now());
        if cfg!(test)
            || !w.is_visible()
            || cx.reduce_motion()
            || value <= 0.0001 && !self.target
            || value >= 0.9999 && self.target
        {
            self.start = None;
            return if self.target { 1. } else { 0. };
        }
        if self.running() {
            w.request_animation_frame();
        }
        value
    }
}
