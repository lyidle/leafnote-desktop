//! A portable, single-file profile. Never initialise an existing, foreign or
//! corrupt file. Creation publishes only a fully committed database.
use crate::installer::files::regular;
use anyhow::{Result, ensure};
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
use std::{path::Path, time::Duration};

pub const NAME: &str = "leafnote.db";
const APPLICATION_ID: i32 = 0x4C4E4F54;
const SCHEMA: &str = include_str!("schema.sql");

fn connect(path: &Path, writable: bool, fresh: bool) -> Result<Connection> {
    let flags = if writable {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let db = Connection::open_with_flags(
        path,
        flags | OpenFlags::SQLITE_OPEN_NOFOLLOW | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    db.busy_timeout(Duration::from_millis(900))?;
    db.execute_batch(
        "PRAGMA foreign_keys = ON; PRAGMA trusted_schema = OFF; PRAGMA temp_store = MEMORY;",
    )?;
    if !fresh {
        let marker: i32 = db.query_row("PRAGMA application_id", [], |row| row.get(0))?;
        let revision: i32 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        ensure!(marker == APPLICATION_ID && revision == 1);
        let extra: i64 = db.query_row(
            "SELECT count(*) FROM sqlite_schema WHERE type IN ('trigger', 'view')",
            [],
            |r| r.get(0),
        )?;
        ensure!(extra == 0);
    }
    Ok(db)
}

fn exists(path: &Path) -> Result<bool> {
    let exists = regular(path)?.is_some();
    // The rollback journal must also be a regular file. The profile does
    // not use shared memory or WAL, including during moves and uninstalls.
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("Invalid database path"))?;
    for suffix in ["-wal", "-shm", "-journal"] {
        let sidecar = parent.join(format!("{NAME}{suffix}"));
        ensure!(regular(&sidecar)?.is_none() || (exists && suffix == "-journal"));
    }
    Ok(exists)
}

pub fn open(path: &Path) -> Result<Option<Connection>> {
    if !exists(path)? {
        return Ok(None);
    }
    // Open in read/write mode only for recovery of a hot journal.
    let hot = path.with_extension("db-journal").try_exists()?;
    Ok(Some(connect(path, hot, false)?))
}

pub fn write(
    path: &Path,
    create_only: bool,
    apply: impl FnOnce(&Transaction<'_>) -> Result<()>,
) -> Result<()> {
    let fresh = !exists(path)?;
    ensure!(fresh || !create_only);
    let temp = if fresh {
        Some(tempfile::NamedTempFile::new_in(path.parent().unwrap())?.into_temp_path())
    } else {
        None
    };
    let mut db = connect(temp.as_deref().unwrap_or(path), true, fresh)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if fresh {
        tx.execute_batch(SCHEMA)?;
    }
    apply(&tx)?;
    tx.commit()?;
    drop(db);
    if let Some(temp) = temp {
        temp.persist_noclobber(path)?;
    }
    Ok(())
}

pub fn check(root: &Path) -> Result<bool> {
    let Some(db) = open(&root.join(NAME))? else {
        return Ok(false);
    };
    let first: String = db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    ensure!(first == "ok" && !db.prepare("PRAGMA foreign_key_check")?.exists([])?);
    Ok(true)
}
