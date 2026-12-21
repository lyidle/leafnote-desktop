//! No UI frameworks, user-supplied panic payloads or platform credentials in
//! a crash handler. The reporter is a fresh process and never opens the store.
use crate::i18n::tr;
use std::{
    path::{Path, PathBuf},
    sync::{
        RwLock,
        atomic::{AtomicBool, Ordering},
    },
};

static ROOT: RwLock<Option<PathBuf>> = RwLock::new(None);
static REPORTED: AtomicBool = AtomicBool::new(false);
const FLAG: &str = "--report-panic";

pub(crate) fn silent() -> bool {
    cfg!(test)
        || std::env::var_os("LEAFNOTE_NO_ACTIVATE").as_deref() == Some(std::ffi::OsStr::new("1"))
        || std::env::args_os().skip(1).any(|a| {
            a == "--snapshots" || a == "--snap-setup" || a == "--qa" || a == "--verify-package"
        })
}
pub(crate) fn attach(home: &Path) {
    if let Ok(mut dir) = ROOT.write() {
        *dir = Some(home.to_owned());
    }
}
// Reuse the exclusive instance lock as the shutdown marker. A stale byte
// indicates an interruption (power loss and forced exits included).
static MARK: RwLock<Option<std::fs::File>> = RwLock::new(None);
pub(crate) fn mark(home: &Path, lock: &std::fs::File) -> bool {
    if silent() {
        return false;
    }
    attach(home);
    let Ok(handle) = lock.try_clone() else {
        return false;
    };
    let interrupted = handle.metadata().is_ok_and(|m| m.len() != 0);
    finish();
    if handle.set_len(1).is_ok()
        && let Ok(mut pending) = MARK.write()
    {
        *pending = Some(handle);
    }
    interrupted
}
pub(crate) fn finish() {
    if let Ok(mut pending) = MARK.write()
        && let Some(lock) = pending.take()
    {
        let _ = lock.set_len(0);
    }
}
fn report() {
    crate::native_report::show(
        tr("墨页"),
        tr("程序发生异常。重新打开后，可在「存储与迁移」中导出运行日志。"),
        tr("关闭窗口"),
    );
}
/// Record only a source basename and line, never the build tree or error payload.
#[track_caller]
pub(crate) fn caller() -> String {
    let at = std::panic::Location::caller();
    source(at.file(), at.line())
}
fn source(file: &str, line: u32) -> String {
    let name = file
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("?")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
        .take(80)
        .collect::<String>();
    format!("{name}:{line}")
}
pub(crate) fn init() -> bool {
    if std::env::args_os().nth(1).is_some_and(|v| v == FLAG) {
        if !silent() {
            report();
        }
        return true;
    }
    if silent() {
        return false;
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let at = info
            .location()
            .map(|p| source(p.file(), p.line()))
            .unwrap_or_default();
        if let Ok(slot) = ROOT.try_read()
            && let Some(home) = slot.as_deref()
        {
            crate::storage::maintenance::panic_at(home, &at);
        }
        if !REPORTED.swap(true, Ordering::AcqRel)
            && let Ok(exe) = std::env::current_exe()
        {
            let mut child = std::process::Command::new(exe);
            child
                .arg(FLAG)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                child.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
            }
            // During setup the temporary binary must stay alive until the report closes.
            if std::env::args_os().any(|s| s == "--install" || s == "--uninstall") {
                let _ = child.status();
            } else if let Ok(mut process) = child.spawn() {
                let _ = std::thread::Builder::new()
                    .name("report-exit".into())
                    .spawn(move || {
                        let _ = process.wait();
                        REPORTED.store(false, Ordering::Release);
                    });
            } else {
                REPORTED.store(false, Ordering::Release);
            }
        }
        if cfg!(debug_assertions) {
            previous(info);
        }
    }));
    false
}
#[cfg(test)]
mod tests {
    #[test]
    fn strips_parent_and_untrusted_control_characters() {
        assert_eq!(
            super::source("X:\\customer\\folder/file.rs", 42),
            "file.rs:42"
        );
        assert_eq!(super::source("/srv/account/pa\nnic.rs", 13), "panic.rs:13");
        assert!(super::silent());
    }
}
