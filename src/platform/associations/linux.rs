//! Desktop environments group all Markdown suffixes under one MIME type.
use super::*;
use crate::{i18n::tr, linux::desktop_entry};
use anyhow::Context;
use std::{fs, process::Command};

const TYPES: [&str; 2] = ["text/markdown", "text/plain"];

fn id(exe: &Path) -> String {
    format!(
        "dev.leafnote.{}.desktop",
        super::super::startup::install_id(exe)
    )
}
fn current(mime: &str) -> Result<String> {
    let result = Command::new("xdg-mime")
        .args(["query", "default", mime])
        .output()?;
    ensure!(result.status.success(), "xdg-mime query");
    Ok(String::from_utf8(result.stdout)?.trim().to_string())
}
fn set(mime: &str, app: &str) -> Result<()> {
    ensure!(
        !app.starts_with('-')
            && !app.contains(['/', '\\', '\n', '\r'])
            && app.ends_with(".desktop"),
        "Invalid desktop ID"
    );
    ensure!(
        Command::new("xdg-mime")
            .args(["default", app, mime])
            .status()?
            .success(),
        "xdg-mime default"
    );
    Ok(())
}
fn extensions(mime: &str) -> Extensions {
    if mime == TYPES[0] {
        markdown()
    } else {
        vec!["txt"]
    }
}

pub(super) fn inspect(exe: &Path) -> Result<Vec<Status>> {
    let own = id(exe);
    TYPES
        .into_iter()
        .map(|mime| {
            let app = current(mime)?;
            Ok(Status {
                extensions: extensions(mime),
                ours: app == own,
                current: (!app.is_empty()).then_some(app),
            })
        })
        .collect()
}

pub(super) fn request(exe: &Path, changes: &Changes) -> Result<String> {
    let dir = directories::BaseDirs::new()
        .context("XDG_DATA_HOME")?
        .data_dir()
        .join("applications");
    let own = id(exe);
    let path = dir.join(&own);
    let mut previous = [String::new(), String::new()];
    if path.try_exists()? {
        ensure!(
            !path.is_symlink() && path.is_file() && path.metadata()?.len() < 65536,
            "Invalid desktop file"
        );
        let content = fs::read_to_string(&path)?;
        for (n, record) in previous.iter_mut().enumerate() {
            *record = content
                .lines()
                .find_map(|l| l.strip_prefix(&format!("X-Previous-{n}=")))
                .unwrap_or_default()
                .to_string();
        }
    }
    let mut plan = vec![];
    for (n, mime) in TYPES.into_iter().enumerate() {
        let group = extensions(mime);
        let app = current(mime)?;
        if group.iter().any(|ext| changes.bind.contains(ext)) && app != own {
            ensure!(!app.chars().any(char::is_control), "Invalid desktop ID");
            previous[n] = app;
            plan.push((mime, own.clone()));
        } else if group.iter().any(|ext| changes.release.contains(ext)) && app == own {
            ensure!(
                !previous[n].is_empty() && previous[n] != own,
                tr("请先在系统中选择其他默认应用")
            );
            plan.push((mime, previous[n].clone()));
        }
    }
    let entry = format!(
        "[Desktop Entry]\nName=LeafNote\nType=Application\nNoDisplay=true\nExec={} %F\nMimeType=text/markdown;text/plain;\nX-Previous-0={}\nX-Previous-1={}",
        desktop_entry::quoted(exe)?,
        previous[0],
        previous[1]
    );
    desktop_entry::write(&dir, &own, Some(&entry))?;
    for (mime, app) in plan {
        set(mime, &app)?;
    }
    Ok(tr("文件关联已更新").to_string())
}
