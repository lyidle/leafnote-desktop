#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod domain;
mod i18n;
mod incident;
#[cfg_attr(target_os = "linux", path = "installer/linux.rs")]
mod installer;
#[cfg(target_os = "linux")]
mod linux;
mod markdown;
#[cfg(test)]
mod metrics;
mod native_report;
mod packed;
mod platform;
mod storage;
mod ui;

use anyhow::Result;
use std::{env, path::PathBuf};

// GPUI posts a normal quit (and AppKit may terminate the process itself).
// Startup errors need a distinct status for the setup launcher on both OSes.
fn require_startup<T>(result: Result<T>) -> T {
    result.unwrap_or_else(|error| {
        report_error(&error);
        std::process::exit(1);
    })
}

fn report_error(error: &anyhow::Error) {
    eprintln!("{error:#}");
    if env::var_os("LEAFNOTE_NO_ACTIVATE").as_deref() == Some(std::ffi::OsStr::new("1")) {
        return;
    }
    if !incident::silent() {
        native_report::show(
            i18n::tr(ui::NAME),
            &i18n::user_error(error),
            i18n::tr("关闭窗口"),
        );
    }
}

fn start() -> Result<()> {
    i18n::Language::System.activate();
    if incident::init() {
        return Ok(());
    }
    let args: Vec<_> = env::args_os().skip(1).collect();
    let has = |key: &str| args.iter().any(|arg| arg == key);
    #[cfg(all(feature = "qa", debug_assertions))]
    if has("--snapshots") {
        return ui::qa::screens();
    }
    #[cfg(all(feature = "qa", debug_assertions))]
    #[cfg(not(target_os = "linux"))]
    if has("--snap-setup") {
        return installer::show(false);
    }
    #[cfg(not(target_os = "linux"))]
    if has("--uninstall") {
        return installer::show(true);
    }
    #[cfg(not(target_os = "linux"))]
    if has("--install") {
        return installer::show(false);
    }
    let files: Vec<_> = args
        .iter()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .filter_map(|p| storage::normal_path(&p).ok())
        .collect();
    let home = storage::data_dir()?;
    let (store, cfg) = match storage::Store::open(home.clone()) {
        Ok(loaded) => loaded,
        Err(e)
            if e.downcast_ref::<std::io::Error>().is_some_and(|err| {
                err.raw_os_error() == fs2::lock_contended_error().raw_os_error()
            }) =>
        {
            if has("--login") || has("--login-early") {
                return Ok(());
            }
            return storage::dispatch::send(
                &home,
                storage::dispatch::Request {
                    files,
                    sticky: has("--sticky"),
                },
            );
        }
        Err(e) => return Err(e),
    };
    ui::run(store, cfg, files, has("--sticky"), has("--login-early"));
    Ok(())
}
fn main() {
    require_startup(start());
}

#[cfg(all(test, windows))]
#[test]
fn fatal_startup_reports_failure_without_opening_a_window() -> Result<()> {
    const PROBE: &str = "LEAFNOTE_TEST_STARTUP_FAILURE";
    if env::var_os(PROBE).is_some() {
        require_startup::<()>(Err(anyhow::anyhow!("fixture startup error")));
        unreachable!();
    }
    let output = platform::hidden(env::current_exe()?)
        .args([
            "--exact",
            "fatal_startup_reports_failure_without_opening_a_window",
            "--nocapture",
        ])
        .env(PROBE, "1")
        .env("LEAFNOTE_NO_ACTIVATE", "1")
        .output()?;
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("fixture startup error"));
    Ok(())
}
