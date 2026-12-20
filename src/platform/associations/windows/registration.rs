//! Each installation has its own ProgIDs. A previously unregistered suffix
//! can receive its first file-type mapping. Never replace an existing mapping.
use super::*;
use std::io::{self, ErrorKind};
use winreg::{
    RegValue,
    enums::{KEY_READ, KEY_SET_VALUE, REG_NONE},
    transaction::Transaction,
    types::ToRegValue,
};

const REGISTERED: &str = r"Software\RegisteredApplications";

pub(super) struct Registration {
    pub name: String,
    base: String,
    command: String,
    icon: String,
}

struct Entry {
    path: String,
    name: String,
    value: RegValue,
}

impl Entry {
    fn text(path: impl Into<String>, name: &str, value: &str) -> Self {
        Self {
            path: path.into(),
            name: name.into(),
            value: value.to_reg_value(),
        }
    }

    fn matches(&self, root: &RegKey) -> bool {
        root.open_subkey(&self.path)
            .and_then(|k| k.get_raw_value(&self.name))
            .is_ok_and(|v| v == self.value)
    }
}

impl Registration {
    pub fn new(exe: &Path) -> Result<Self> {
        let path = exe
            .to_str()
            .context(crate::i18n::tr("请使用有效的程序路径"))?;
        ensure!(
            exe.is_absolute() && !path.contains(['"', '\0', '\n', '\r']),
            crate::i18n::tr("程序路径无效")
        );
        let id = crate::platform::startup::install_id(exe);
        Ok(Self {
            name: format!("LeafNote.{id}"),
            base: format!(r"Software\LeafNote\{id}\Capabilities"),
            command: format!(r#""{path}" "%1""#),
            icon: format!(r#""{path}",0"#),
        })
    }

    // These strings participate in byte-for-byte ownership checks. Keep them
    // locale independent so a language change never prevents safe removal.
    fn common(&self) -> Vec<Entry> {
        vec![
            Entry::text(REGISTERED, &self.name, &self.base),
            // Leave ApplicationName absent. Windows uses the executable's
            // FileDescription, never a name differing from the
            // per-copy registration identifier.
            Entry::text(&self.base, "ApplicationDescription", "LeafNote · Markdown"),
            Entry::text(&self.base, "ApplicationIcon", &self.icon),
        ]
    }

    pub fn prog_id(&self, ext: &str) -> String {
        format!("{}.{ext}", self.name)
    }

    fn kinds(&self) -> String {
        format!(r"{}\FileAssociations", self.base)
    }

    fn entries(&self, ext: &str) -> Vec<Entry> {
        let id = self.prog_id(ext);
        let prog = format!(r"Software\Classes\{id}");
        let title = if ext == "txt" {
            "LeafNote · TXT"
        } else {
            "LeafNote · Markdown"
        };
        vec![
            Entry::text(&prog, "", title),
            Entry::text(format!(r"{prog}\DefaultIcon"), "", &self.icon),
            Entry::text(format!(r"{prog}\shell\open\command"), "", &self.command),
            Entry {
                path: format!(r"Software\Classes\.{ext}\OpenWithProgids"),
                name: id.clone(),
                value: RegValue {
                    bytes: vec![],
                    vtype: REG_NONE,
                },
            },
            Entry::text(self.kinds(), &format!(".{ext}"), &id),
        ]
    }

    pub fn registered(&self, ext: &str) -> bool {
        let root = RegKey::predef(HKEY_CURRENT_USER);
        self.common()
            .iter()
            .chain(self.entries(ext).iter())
            .all(|e| e.matches(&root))
    }

    fn first_mapping(&self, ext: &str) -> Entry {
        Entry::text(format!(r"Software\Classes\.{ext}"), "", &self.prog_id(ext))
    }

    pub fn change(&self, changes: &Changes, remove_candidates: bool) -> Result<bool> {
        let root = RegKey::predef(HKEY_CURRENT_USER);
        // A missing RegisteredApplications entry does not prove that our
        // per-install open commands and icons have also been removed.
        if !remove_candidates && changes.bind.is_empty() && !self.common()[0].matches(&root) {
            return Ok(false);
        }
        let new_types: Vec<_> = changes
            .bind
            .iter()
            .copied()
            .filter(|ext| unclaimed(ext))
            .collect();
        let tx = Transaction::new().context(crate::i18n::tr("无法开始文件关联事务"))?;
        let edit = Edit { root, tx: &tx };
        let mut changed = false;
        for ext in &changes.bind {
            for entry in self.entries(ext) {
                changed |= edit.apply(&entry, true)?;
            }
            if new_types.contains(ext) {
                changed |= edit.apply(&self.first_mapping(ext), true)?;
            }
        }
        for ext in &changes.release {
            // Drop only our *own* first mapping. A later system selection or
            // a competing registration is never cleared or replaced.
            changed |= edit.apply(&self.first_mapping(ext), false)?;
            if remove_candidates {
                for entry in self.entries(ext) {
                    changed |= edit.apply(&entry, false)?;
                }
                let prog = format!(r"Software\Classes\{}", self.prog_id(ext));
                for sub in [
                    r"\shell\open\command",
                    r"\shell\open",
                    r"\shell",
                    r"\DefaultIcon",
                    "",
                ] {
                    edit.prune(&format!("{prog}{sub}"))?;
                }
            }
        }
        let add = !changes.bind.is_empty();
        let all = remove_candidates && EXTENSIONS.iter().all(|ext| changes.release.contains(ext));
        if add || all || (remove_candidates && edit.empty(&self.kinds())?) {
            for entry in self.common() {
                changed |= edit.apply(&entry, add)?;
            }
            if !add {
                edit.prune(&self.kinds())?;
                edit.prune(&self.base)?;
                if let Some((parent, _)) = self.base.rsplit_once('\\') {
                    edit.prune(parent)?;
                }
            }
        }
        tx.commit().context(crate::i18n::tr("保存文件关联失败"))?;
        Ok(changed)
    }
}

struct Edit<'a> {
    root: RegKey,
    tx: &'a Transaction,
}

fn optional<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

impl Edit<'_> {
    fn apply(&self, entry: &Entry, add: bool) -> Result<bool> {
        let key = if add {
            self.root.create_subkey_transacted(&entry.path, self.tx)?.0
        } else if let Some(key) = optional(self.root.open_subkey_transacted_with_flags(
            &entry.path,
            self.tx,
            KEY_READ | KEY_SET_VALUE,
        ))? {
            key
        } else {
            return Ok(false);
        };
        if let Some(old) = optional(key.get_raw_value(&entry.name))? {
            if old != entry.value {
                // A conflicting command or value belongs to another party.
                ensure!(
                    !add,
                    crate::i18n::tr("已有同名注册项，未覆盖其他程序的设置")
                );
                return Ok(false);
            }
            if !add {
                key.delete_value(&entry.name)?;
                return Ok(true);
            }
        } else if add {
            key.set_raw_value(&entry.name, &entry.value)?;
            return Ok(true);
        }
        Ok(false)
    }

    fn empty(&self, path: &str) -> Result<bool> {
        let Some(key) = optional(self.root.open_subkey_transacted(path, self.tx))? else {
            return Ok(true);
        };
        let meta = key.query_info()?;
        Ok(meta.sub_keys == 0 && meta.values == 0)
    }
    fn prune(&self, path: &str) -> Result<()> {
        if self.empty(path)? {
            optional(self.root.delete_subkey_transacted(path, self.tx))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_are_per_copy_and_only_touch_named_values_on_shared_keys() -> Result<()> {
        let a = Registration::new(Path::new(r"D:\笔记 (甲)\LeafNote.exe"))?;
        let b = Registration::new(Path::new(r"E:\笔记 (甲)\LeafNote.exe"))?;
        assert_ne!(a.name, b.name);
        assert_eq!(
            a.name,
            Registration::new(Path::new(r"d:\笔记 (甲)\leafnote.exe"))?.name
        );
        assert_eq!(a.command, r#""D:\笔记 (甲)\LeafNote.exe" "%1""#);
        for ext in EXTENSIONS {
            let entries = a.entries(ext);
            assert!(entries.iter().any(|e| e.path == a.kinds()
                && e.name == format!(".{ext}")
                && e.value.to_string() == a.prog_id(ext)));
            for entry in a.common().into_iter().chain(entries) {
                assert!(!entry.path.to_lowercase().contains("userchoice"));
                if entry.path.starts_with(r"Software\Classes\.") || entry.path == REGISTERED {
                    assert!(entry.name.starts_with(&a.name));
                }
            }
        }
        assert!(Registration::new(Path::new("relative.exe")).is_err());
        Ok(())
    }
}
