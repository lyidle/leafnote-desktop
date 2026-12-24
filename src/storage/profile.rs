//! Read and update profile data as a unit. Only small preference values
//! (including themes and key bindings) use JSON inside SQLite.
use super::{Settings, database};
use crate::{
    domain::settings::{Order, Place},
    i18n::Message,
};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};
use std::sync::{
    Mutex,
    atomic::{AtomicU64, Ordering},
};

/// Delayed updates share the same gate as explicit changes and shutdown.
/// Issuing an update never waits on the disk. An older snapshot may finish
/// before its successor, but cannot overwrite an already committed successor.
#[derive(Default)]
pub(super) struct Writer {
    serial: AtomicU64,
    gate: Mutex<()>,
}
impl Writer {
    pub fn issue(&self) -> u64 {
        self.serial.fetch_add(1, Ordering::AcqRel) + 1
    }
    pub fn commit(&self, token: u64, path: &Path, settings: &Settings) -> Result<bool> {
        let _guard = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        if self.serial.load(Ordering::Acquire) != token {
            return Ok(false);
        }
        save(path, settings, false)?;
        Ok(true)
    }
    pub fn finish(&self) {
        self.issue();
        drop(self.gate.lock().unwrap_or_else(|e| e.into_inner()));
    }
}

const MAX: usize = 16 * 1024 * 1024;
fn name(path: &Path) -> Result<&str> {
    path.to_str()
        .context(Message::new("设置中含有无效相对路径"))
}

fn read(db: Connection) -> Result<Settings> {
    let text: String = db.query_row(
        "SELECT options FROM preferences WHERE id=1 AND length(options) < ?1",
        [MAX],
        |r| r.get(0),
    )?;
    let mut cfg: Settings = serde_json::from_str(&text)?;
    let mut query = db.prepare("SELECT id,folder,sort,descending FROM libraries ORDER BY id")?;
    let mut positions =
        db.prepare("SELECT path FROM manual_order WHERE library_id=? ORDER BY ordinal")?;
    let mut libs = query.query([])?;
    let mut active = false;
    while let Some(r) = libs.next()? {
        let id: i64 = r.get(0)?;
        let folder: String = r.get(1)?;
        let folder = (!folder.is_empty()).then(|| PathBuf::from(folder));
        let sort = serde_json::from_value(serde_json::Value::String(r.get(2)?))?;
        let descending = r.get(3)?;
        let manual = positions
            .query_map([id], |row| Ok(PathBuf::from(row.get::<_, String>(0)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        if id == 1 {
            cfg.directory = folder;
            cfg.sort = sort;
            cfg.descending = descending;
            cfg.manual = manual;
            active = true;
        } else {
            cfg.orders.push(Order {
                folder,
                sort,
                descending,
                manual,
            });
        }
    }
    ensure!(active);
    cfg.recent = db
        .prepare("SELECT path FROM recent ORDER BY ordinal LIMIT 14")?
        .query_map([], |r| Ok(PathBuf::from(r.get::<_, String>(0)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut places = db.prepare(
        "SELECT path,size,modified_ms,caret,top,sticky FROM documents ORDER BY ordinal LIMIT 256",
    )?;
    let mut rows = places.query([])?;
    while let Some(row) = rows.next()? {
        cfg.places.push(Place {
            path: PathBuf::from(row.get::<_, String>(0)?),
            size: row.get(1)?,
            modified_ms: row.get(2)?,
            caret: row.get(3)?,
            top: row.get(4)?,
            sticky: row
                .get::<_, Option<String>>(5)?
                .map(|s| serde_json::from_str(&s))
                .transpose()?,
        });
    }
    Ok(cfg)
}

pub fn load(path: &Path) -> Result<Option<Settings>> {
    database::open(path)
        .and_then(|db| db.map(read).transpose())
        .with_context(|| Message::value("无法读取设置，原文件已保留 · {0}", path.display()))
}

pub fn save(path: &Path, settings: &Settings, create_only: bool) -> Result<()> {
    let mut prefs = serde_json::to_value(settings)?; // omit file lists from preferences below
    let fields = prefs.as_object_mut().unwrap();
    for field in [
        "sort",
        "descending",
        "directory",
        "manual",
        "orders",
        "recent",
    ] {
        fields.remove(field);
    }
    let text = serde_json::to_string(&prefs)?;
    ensure!(text.len() < MAX, Message::new("设置项过多"));
    database::write(path, create_only, |tx| {
        tx.execute("INSERT INTO preferences VALUES(1, ?1) ON CONFLICT(id) DO UPDATE SET options=excluded.options WHERE options<>excluded.options",[text])?;
        // Reuse saved manual orders on ordinary preference changes. A library
        // switch can permute ids, so replace the list in a single transaction.
        let active = (
            &settings.directory,
            settings.sort,
            settings.descending,
            &settings.manual,
        );
        let libraries = std::iter::once(active).chain(
            settings
                .orders
                .iter()
                .map(|o| (&o.folder, o.sort, o.descending, &o.manual)),
        );
        let mut folders = tx.prepare("SELECT folder FROM libraries ORDER BY id")?;
        let existing = folders
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let names = libraries
            .clone()
            .map(|(folder, ..)| {
                folder
                    .as_deref()
                    .map(name)
                    .transpose()
                    .map(Option::unwrap_or_default)
            })
            .collect::<Result<Vec<_>>>()?;
        if existing != names {
            tx.execute("DELETE FROM libraries", [])?;
        }
        let mut library=tx.prepare("INSERT INTO libraries VALUES(?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET sort=excluded.sort, descending=excluded.descending WHERE sort<>excluded.sort OR descending<>excluded.descending")?;
        let mut add = tx.prepare("INSERT INTO manual_order VALUES(?1,?2,?3)")?;
        let mut order =
            tx.prepare("SELECT path FROM manual_order WHERE library_id=? ORDER BY ordinal")?;
        for (index, (_, sort, down, manual)) in libraries.enumerate() {
            let id = index + 1;
            library.execute(params![
                id,
                names[index],
                serde_json::to_value(sort)?.as_str(),
                down
            ])?;
            let mut rows = order.query([id])?;
            let mut n = 0;
            let mut same = true;
            while let Some(row) = rows.next()? {
                if manual.get(n).and_then(|p| p.to_str()) != Some(row.get_ref(0)?.as_str()?) {
                    same = false;
                    break;
                }
                n += 1;
            }
            drop(rows);
            if !same || n != manual.len() {
                tx.execute("DELETE FROM manual_order WHERE library_id=?", [id])?;
                for (n, p) in manual.iter().enumerate() {
                    add.execute(params![id, n, name(p)?])?;
                }
            }
        }
        tx.execute_batch("DELETE FROM recent; DELETE FROM documents;")?;
        let mut recent = tx.prepare("INSERT INTO recent VALUES(?1,?2)")?;
        for (n, path) in settings.recent.iter().enumerate() {
            recent.execute(params![n, name(path)?])?;
        }
        let mut document = tx.prepare("INSERT INTO documents VALUES(?1,?2,?3,?4,?5,?6,?7)")?;
        for (n, p) in settings.places.iter().take(256).enumerate() {
            document.execute(params![
                n,
                name(&p.path)?,
                p.size,
                p.modified_ms,
                p.caret,
                p.top,
                p.sticky.map(|r| serde_json::to_string(&r)).transpose()?
            ])?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{Store, index::Sort, normal_path};

    /// The Windows checks consume the exact preference row written by this build.
    #[test]
    fn native_profile_fixture() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join(database::NAME);
        save(&file, &Settings::default(), true)?;
        let stored = load(&file)?.unwrap();
        assert!(stored.sync && stored.sync_mode && stored.auto_hide);
        if std::env::var_os("LEAFNOTE_PRINT_TEST_PREFS").is_some() {
            let db = database::open(&file)?.unwrap();
            let text: String =
                db.query_row("SELECT options FROM preferences WHERE id=1", [], |r| {
                    r.get(0)
                })?;
            println!("TEST_PREFS={text}");
        }
        Ok(())
    }

    #[test]
    fn database_roundtrip_keeps_distinct_libraries_and_portable_paths() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = normal_path(dir.path())?;
        let (store, mut cfg) = Store::open(root.clone())?;
        let db = root.join(database::NAME);
        assert!(!db.exists());
        let note = store.notes.join("旅行.md");
        cfg.remember(note.clone());
        cfg.places.push(Place {
            path: note.clone(),
            size: 70,
            modified_ms: 4,
            caret: 35,
            top: 12,
            sticky: Some([100, 120, 500, 300]),
        });
        cfg.sort = Sort::Manual;
        cfg.manual = vec![note.clone()];
        let dir2 = root.join("外部");
        cfg.switch_library(Some(dir2.clone()));
        cfg.sort = Sort::Name;
        store.save(&cfg)?;
        assert!(database::check(&root)?);
        let conn = database::open(&db)?.unwrap();
        assert_eq!(
            conn.query_row("SELECT path FROM manual_order", [], |row| row
                .get::<_, String>(0))?,
            "旅行.md"
        );
        drop(conn);
        cfg.manual = vec![note.clone(), note.clone()];
        assert!(store.save(&cfg).is_err());
        drop(store);
        let (_, mut saved) = Store::open(root)?;
        assert_eq!(saved.directory, Some(dir2));
        assert!(saved.manual.is_empty());
        saved.switch_library(None);
        assert_eq!(saved.manual, std::slice::from_ref(&note));
        assert_eq!(saved.places[0].path, note);
        assert_eq!(saved.places[0].sticky, Some([100, 120, 500, 300]));
        Ok(())
    }
}

#[test]
fn old_snapshot_cannot_overwrite_new_preferences_or_recreate_moved_data() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let (mut store, mut cfg) = super::Store::open(temp.path().join("data"))?;
    let previous = store.deferred_save(&cfg);
    cfg.auto_save = [true, true];
    store.save(&cfg)?;
    assert!(!previous()?);
    let old = store.root.join(database::NAME);
    assert_eq!(load(&old)?.unwrap().auto_save, [true, true]);
    let delayed = store.deferred_save(&cfg);
    let parent = temp.path().join("migration");
    std::fs::create_dir(&parent)?;
    store.change_data(&parent, &store.notes.clone(), &cfg)?;
    assert!(!delayed()?);
    assert!(database::check(&store.root)?);
    Ok(())
}
