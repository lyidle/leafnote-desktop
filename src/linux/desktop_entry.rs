//! Only explicit settings actions write XDG files. Scope each entry to its executable.
use anyhow::{Context, Result, ensure};
use std::{fs, io::Write, path::Path};

pub(crate) fn quoted(exe: &Path) -> Result<String> {
    let path = exe.to_str().context("Desktop entries require UTF-8")?;
    ensure!(
        exe.is_absolute() && !path.chars().any(char::is_control),
        "Invalid Exec path"
    );
    // Exec quoting is interpreted after parsing the desktop string value.
    let mut result = String::from("\"");
    for ch in path.chars() {
        match ch {
            '%' => result.push_str("%%"),
            '\\' => result.push_str("\\\\\\\\"),
            '"' | '`' | '$' => {
                result.push_str("\\\\");
                result.push(ch);
            }
            _ => result.push(ch),
        }
    }
    result.push('"');
    Ok(result)
}

pub(crate) fn write(dir: &Path, id: &str, data: Option<&str>) -> Result<()> {
    ensure!(
        dir.is_absolute() && !dir.is_symlink() && !id.contains(['/', '\\', '\0']),
        "Invalid desktop entry"
    );
    let path = dir.join(id);
    let present = match fs::symlink_metadata(&path) {
        Ok(meta) => {
            ensure!(
                meta.is_file() && meta.len() < 65536,
                "Unexpected desktop entry"
            );
            let old = fs::read_to_string(&path)?;
            ensure!(
                old.lines()
                    .any(|s| s == format!("X-Managed-By={}", env!("CARGO_PKG_NAME"))),
                "Desktop entry belongs to a different application"
            );
            true
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(e.into()),
    };
    if let Some(data) = data {
        fs::create_dir_all(dir)?;
        let mut entry = tempfile::NamedTempFile::new_in(dir)?;
        writeln!(entry, "{data}\nX-Managed-By={}", env!("CARGO_PKG_NAME"))?;
        entry.as_file().sync_all()?;
        if present {
            entry.persist(path)?;
        } else {
            entry.persist_noclobber(path)?;
        }
    } else if present {
        fs::remove_file(&path)?;
    }
    Ok(())
}

pub(crate) fn autostart(exe: &Path, identity: &str, enable: bool, early: bool) -> Result<()> {
    let dir = directories::BaseDirs::new()
        .context("XDG_CONFIG_HOME")?
        .config_dir()
        .join("autostart");
    let name = format!("{identity}.desktop");
    if !enable {
        return write(&dir, &name, None);
    }
    let phase = if early {
        "\nX-KDE-autostart-phase=1"
    } else {
        ""
    };
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=LeafNote\nExec={} --login\nTerminal=false{phase}",
        quoted(exe)?
    );
    write(&dir, &name, Some(&entry))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exec_paths_are_data_and_foreign_entries_are_preserved() -> Result<()> {
        assert_eq!(quoted(Path::new("/tmp/a b%f"))?, "\"/tmp/a b%%f\"");
        assert!(quoted(Path::new("/tmp/tool\nExec=other")).is_err());
        let tmp = tempfile::tempdir()?;
        let id = "test.desktop";
        write(tmp.path(), id, Some("[Desktop Entry]\nName=Example"))?;
        write(tmp.path(), id, None)?;
        fs::write(tmp.path().join(id), "unrelated")?;
        assert!(write(tmp.path(), id, None).is_err());
        assert!(write(tmp.path(), id, Some("replaced")).is_err());
        assert_eq!(fs::read_to_string(tmp.path().join(id))?, "unrelated");
        Ok(())
    }
}
