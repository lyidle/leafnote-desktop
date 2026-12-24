//! StatusNotifierItem uses the desktop's own menu. Keep D-Bus I/O off the UI thread.
use super::lifecycle::{Action, menu, name};
use gpui_kit::{App, Global, Window};
use ksni::TrayMethods;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

type Items = Vec<Option<(Action, &'static str, &'static str)>>;
struct Indicator {
    send: async_channel::Sender<Action>,
    online: Arc<AtomicBool>,
    items: Items,
    title: &'static str,
    icon: ksni::Icon,
}

impl ksni::Tray for Indicator {
    fn id(&self) -> String {
        env!("CARGO_PKG_NAME").to_owned()
    }
    fn title(&self) -> String {
        self.title.to_owned()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![self.icon.clone()]
    }
    fn watcher_online(&self) {
        self.online.store(true, Ordering::Release);
    }
    fn watcher_offline(&self, _: ksni::OfflineReason) -> bool {
        if self.online.swap(false, Ordering::AcqRel) {
            // Never strand a hidden window when the desktop drops its watcher.
            let _ = self.send.try_send(Action::Open);
        }
        true
    }
    fn activate(&mut self, _: i32, _: i32) {
        let _ = self.send.try_send(Action::Open);
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        self.items
            .iter()
            .map(|item| match *item {
                None => ksni::MenuItem::Separator,
                Some((action, label, _)) => ksni::menu::StandardItem {
                    label: label.replace('_', "__"),
                    activate: Box::new(move |this: &mut Self| {
                        let _ = this.send.try_send(action);
                    }),
                    ..Default::default()
                }
                .into(),
            })
            .collect()
    }
}

enum Change {
    Icon(u32),
    Menu(&'static str, Items),
}
struct Tray {
    updates: async_channel::Sender<Change>,
    online: Arc<AtomicBool>,
    color: std::cell::Cell<u32>,
}
impl Global for Tray {}

pub(super) fn install(cx: &mut App, dispatch: impl Fn(Action, &mut App) + 'static) {
    let (send, recv) = async_channel::bounded(32);
    let (updates, changes) = async_channel::unbounded();
    let online = Arc::new(AtomicBool::new(false));
    let entry = Indicator {
        send: send.clone(),
        online: online.clone(),
        title: name(),
        items: menu().into(),
        icon: badge::render(0x4858ce),
    };
    cx.set_global(Tray {
        updates,
        online: online.clone(),
        color: std::cell::Cell::new(0x4858ce),
    });
    cx.background_executor()
        .spawn(async move {
            let Ok(handle) = entry.spawn().await else {
                return;
            };
            while let Ok(change) = changes.recv().await {
                if handle
                    .update(move |icon| match change {
                        Change::Icon(color) => icon.icon = badge::render(color),
                        Change::Menu(title, items) => {
                            icon.title = title;
                            icon.items = items;
                        }
                    })
                    .await
                    .is_none()
                {
                    break;
                }
            }
            online.store(false, Ordering::Release);
            handle.shutdown().await;
        })
        .detach();
    cx.spawn(async move |cx| {
        while let Ok(action) = recv.recv().await {
            cx.update(|cx| dispatch(action, cx));
        }
    })
    .detach();
    cx.on_app_quit(|cx| {
        cx.remove_global::<Tray>();
        std::future::ready(())
    })
    .detach();
}

pub(super) fn translate(cx: &App) {
    if let Some(tray) = cx.try_global::<Tray>() {
        let _ = tray.updates.try_send(Change::Menu(name(), menu().into()));
    }
}

pub(in crate::ui) fn prompt_display(
    cx: &App,
) -> Option<std::rc::Rc<dyn gpui_kit::PlatformDisplay>> {
    cx.primary_display()
}
pub(super) fn hide(w: &Window, cx: &App) -> bool {
    cx.try_global::<Tray>().is_some_and(|tray| {
        tray.online.load(Ordering::Acquire)
            && !tray.updates.is_closed()
            && crate::linux::map(w, false).is_ok()
    })
}
pub(super) fn shown(w: &Window) -> bool {
    crate::linux::mapped(w)
}
pub(super) fn show(w: &Window, cx: &App) {
    let _ = crate::linux::map(w, true);
    cx.activate(true);
    w.activate_window();
}
pub(super) fn set_shown(w: &Window, visible: bool, cx: &App) {
    if visible {
        show(w, cx);
    } else if !hide(w, cx) {
        w.minimize_window();
    }
}

pub(super) mod badge {
    use super::*;
    pub(super) fn render(color: u32) -> ksni::Icon {
        let mut mask =
            image::load_from_memory(include_bytes!(concat!(env!("OUT_DIR"), "/badge-32.png")))
                .expect("bundled badge")
                .into_rgba8();
        let fg = crate::domain::tones::on_color(color);
        for pixel in mask.pixels_mut() {
            let t = u32::from(pixel[0]);
            for (value, bit) in pixel.0[..3].iter_mut().zip([16, 8, 0]) {
                *value = ((((color >> bit) & 255) * (255 - t) + ((fg >> bit) & 255) * t + 127)
                    / 255) as u8;
            }
            pixel.0.rotate_right(1);
        }
        ksni::Icon {
            width: 32,
            height: 32,
            data: mask.into_raw(),
        }
    }
    pub(in crate::ui) fn sync(color: u32, cx: &mut App) {
        if let Some(tray) = cx.try_global::<Tray>()
            && tray.color.replace(color) != color
        {
            let _ = tray.updates.try_send(Change::Icon(color));
        }
    }
}
