//! One native event source per process, owned by the GUI thread. The callback
//! only queues presses. Window creation and UI work run on GPUI's executor.
use crate::domain::shortcuts::{Bindings, Cmd};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use gpui_kit::{App, Global};
use std::collections::BTreeMap;

type Slots = BTreeMap<Cmd, HotKey>;
struct NativeKeys {
    manager: Option<GlobalHotKeyManager>,
    active: Slots,
}
impl Global for NativeKeys {}
impl Drop for NativeKeys {
    fn drop(&mut self) {
        if let Some(manager) = &self.manager {
            for &key in self.active.values() {
                let _ = manager.unregister(key);
            }
        }
    }
}
fn parse(key: &str) -> Option<HotKey> {
    let hotkey = key.replace("Win + ", "Super + ").parse::<HotKey>().ok()?;
    (!hotkey.mods.is_empty()
        || key
            .strip_prefix('F')
            .and_then(|x| x.parse::<u8>().ok())
            .is_some_and(|n| (1..=24).contains(&n)))
    .then_some(hotkey)
}

// Reserve all new combinations before retiring the existing ones. Reusing
// a shortcut for another action changes only the command table.
fn replace(
    active: &mut Slots,
    desired: Slots,
    register: impl Fn(HotKey) -> bool,
    unregister: impl Fn(HotKey),
) -> Result<(), Cmd> {
    let mut added = Vec::new();
    for (&cmd, &key) in &desired {
        if active.values().any(|old| *old == key) {
            continue;
        }
        if !register(key) {
            for key in added {
                unregister(key);
            }
            return Err(cmd);
        }
        added.push(key);
    }
    for &key in active.values() {
        if !desired.values().any(|next| *next == key) {
            unregister(key);
        }
    }
    *active = desired;
    Ok(())
}

// A startup conflict may have cleared while the app was open. Only retry
// unbound commands on a user save (including the same chord), never on a timer.
fn acquire_unbound(active: &mut Slots, keys: &Bindings, register: impl Fn(HotKey) -> bool) {
    for &cmd in Cmd::ALL {
        if cmd.global()
            && let std::collections::btree_map::Entry::Vacant(slot) = active.entry(cmd)
            && let Some(key) = parse(keys.key(cmd))
            && register(key)
        {
            slot.insert(key);
        }
    }
}

// On startup, after a bulk reset or a failed save, the on-disk bindings
// are authoritative. Keep reusable reservations, retire stale ones, then
// try every free key. One OS conflict must not disable unrelated commands.
fn reconcile(
    active: &mut Slots,
    keys: &Bindings,
    register: impl Fn(HotKey) -> bool,
    unregister: impl Fn(HotKey),
) {
    let mut keep = Slots::new();
    for &cmd in Cmd::ALL {
        if cmd.global()
            && let Some(key) = parse(keys.key(cmd))
            && active.values().any(|&k| k == key)
        {
            keep.insert(cmd, key);
        }
    }
    for &key in active.values() {
        if !keep.values().any(|&k| k == key) {
            unregister(key);
        }
    }
    *active = keep;
    acquire_unbound(active, keys, register);
}

pub(super) fn saved(keys: &Bindings, cx: &mut App) -> Option<Cmd> {
    cx.try_global::<NativeKeys>()?;
    let native = cx.global_mut::<NativeKeys>();
    let manager = native.manager.as_ref();
    reconcile(
        &mut native.active,
        keys,
        |k| manager.is_some_and(|m| m.register(k).is_ok()),
        |k| {
            if let Some(m) = manager {
                let _ = m.unregister(k);
            }
        },
    );
    Cmd::ALL
        .iter()
        .copied()
        .find(|&cmd| cmd.global() && !keys.key(cmd).is_empty() && !native.active.contains_key(&cmd))
}

pub(super) fn registered(cmd: Cmd, cx: &App) -> bool {
    cx.try_global::<NativeKeys>()
        .is_some_and(|v| v.active.contains_key(&cmd))
}
pub(super) fn blocked(cmd: Cmd, keys: &Bindings, cx: &App) -> bool {
    cmd.global()
        && !keys.key(cmd).is_empty()
        && cx.try_global::<NativeKeys>().is_some()
        && !registered(cmd, cx)
}
pub(super) fn sync(old: &Bindings, next: &Bindings, cx: &mut App) -> Result<(), Cmd> {
    let Some(native) = cx.try_global::<NativeKeys>() else {
        return Ok(());
    };
    let mut desired = Slots::new();
    for &cmd in Cmd::ALL {
        let key = next.key(cmd);
        if !cmd.global() || key.is_empty() {
            continue;
        }
        // A conflict at startup must not prevent unrelated edits.
        if key == old.key(cmd) && !native.active.contains_key(&cmd) {
            continue;
        }
        desired.insert(cmd, parse(key).ok_or(cmd)?);
    }
    let native = cx.global_mut::<NativeKeys>();
    let manager = native.manager.as_ref();
    let register = |k| manager.is_some_and(|m| m.register(k).is_ok());
    replace(&mut native.active, desired, register, |k| {
        if let Some(m) = manager {
            let _ = m.unregister(k);
        }
    })?;
    acquire_unbound(&mut native.active, next, register);
    Ok(())
}

pub(super) fn install(keys: &Bindings, cx: &mut App, dispatch: impl Fn(Cmd, &mut App) + 'static) {
    if cfg!(test)
        || std::env::args_os().any(|s| s == "--snapshots" || s == "--snap-setup" || s == "--smoke")
        || cx.try_global::<NativeKeys>().is_some()
    {
        return;
    }
    let manager = GlobalHotKeyManager::new().ok();
    let (tx, rx) = async_channel::bounded(32);
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.state == HotKeyState::Pressed {
            let _ = tx.try_send(event.id);
        }
    }));
    cx.set_global(NativeKeys {
        manager,
        active: Slots::new(),
    });
    saved(keys, cx);
    cx.spawn(async move |cx| {
        while let Ok(id) = rx.recv().await {
            cx.update(|cx| {
                let Some(native) = cx.try_global::<NativeKeys>() else {
                    return;
                };
                let cmd = native
                    .active
                    .iter()
                    .find(|(_, k)| k.id() == id)
                    .map(|(&c, _)| c);
                if let Some(cmd) = cmd {
                    dispatch(cmd, cx);
                }
            });
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bulk_clear_releases_every_key_and_reset_recovers_available_ones() {
        use std::cell::RefCell;
        let defaults = Bindings::default();
        let mut active = Slots::new();
        acquire_unbound(&mut active, &defaults, |_| true);
        let original = active.clone();
        assert!(original.len() >= 2);
        let removed = RefCell::new(Vec::new());
        reconcile(
            &mut active,
            &Bindings::cleared(),
            |_| panic!("unexpected registration"),
            |k| removed.borrow_mut().push(k),
        );
        assert!(active.is_empty());
        assert_eq!(
            removed.into_inner(),
            original.values().copied().collect::<Vec<_>>()
        );
        let blocked = *original.values().next().unwrap();
        reconcile(
            &mut active,
            &defaults,
            |k| k != blocked,
            |_| panic!("no reservations"),
        );
        assert_eq!(active.len() + 1, original.len());
        assert!(!active.values().any(|&k| k == blocked));
        reconcile(
            &mut active,
            &defaults,
            |k| k == blocked,
            |_| panic!("existing reservations are reusable"),
        );
        assert_eq!(active, original);
    }

    #[test]
    fn saving_after_a_conflict_retries_only_the_unbound_key() {
        let mut keys = Bindings::default();
        let missing = *Cmd::ALL.iter().find(|c| c.global()).unwrap();
        let held = parse(keys.key(missing)).unwrap();
        let mut active = Slots::new();
        acquire_unbound(&mut active, &keys, |key| key != held);
        assert!(!active.contains_key(&missing));
        let others = active.clone();
        acquire_unbound(&mut active, &keys, |key| {
            assert_eq!(key, held);
            true
        });
        assert_eq!(active.remove(&missing), Some(held));
        assert_eq!(active, others);
        keys.set(missing, String::new()).unwrap();
        acquire_unbound(&mut active, &keys, |_| {
            panic!("a cleared key must stay unbound")
        });
    }

    #[test]
    fn reserved_combinations_are_not_lost_on_conflict() {
        use std::cell::RefCell;
        let mut global = Cmd::ALL.iter().copied().filter(|c| c.global());
        let a = global.next().unwrap();
        let b = global.next().unwrap();
        let original = parse(a.default_key()).unwrap();
        let next = parse("Ctrl + F7").unwrap();
        let conflict = parse("Ctrl + F8").unwrap();
        let mut active = Slots::from([(a, original)]);
        let removed = RefCell::new(Vec::new());
        assert_eq!(
            replace(
                &mut active,
                Slots::from([(a, next), (b, conflict)]),
                |k| k != conflict,
                |k| removed.borrow_mut().push(k)
            ),
            Err(b)
        );
        assert_eq!(active, Slots::from([(a, original)]));
        assert_eq!(removed.into_inner(), vec![next]);
        for c in Cmd::ALL.iter().filter(|c| c.global()) {
            assert!(parse(c.default_key()).is_some(), "{c:?}");
        }
        assert!(parse("a").is_none());
    }
}
