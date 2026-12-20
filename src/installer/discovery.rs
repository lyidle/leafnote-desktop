//! Installed copies are discovered without registering, launching or repairing them.
//! OS records only supply candidates. Typed paths use exactly the same checks.
use super::{Install, Receipt};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[cfg(target_os = "macos")]
#[path = "discovery/macos.rs"]
mod platform;
#[cfg(windows)]
#[path = "discovery/windows.rs"]
mod platform;

const NAME: &str = "LeafNote";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Existing {
    pub(super) dir: PathBuf,
    pub(super) version: String,
}

pub(super) fn at(dir: &Path) -> Option<Existing> {
    if !dir.is_absolute() || dir.file_name()? != NAME {
        return None;
    }
    let record = Receipt::read(dir).ok()?;
    if !valid_version(&record.version) || !digest(&record.sha256) || !matches_receipt(dir, &record)
    {
        return None;
    }
    verified_payload(dir, &record)?;
    // An uninstall/reinstall may have raced the (potentially large) file read.
    if Receipt::read(dir).ok()? != record {
        return None;
    }
    Some(Existing {
        dir: record.spec.dir,
        version: record.version,
    })
}

// Deserialization can ignore unknown fields or supply a missing Option.
// Never replace a record whose complete schema we cannot preserve.
pub(super) fn matches_receipt(dir: &Path, record: &Receipt) -> bool {
    use std::io::Read;
    let exact = || -> Option<bool> {
        let path = dir.join(super::RECEIPT);
        let len = super::files::regular(&path).ok()??.len();
        if len > 65536 {
            return None;
        }
        let mut bytes = Vec::with_capacity(len as usize);
        std::fs::File::open(path)
            .ok()?
            .take(65537)
            .read_to_end(&mut bytes)
            .ok()?;
        Some(
            bytes.len() as u64 == len
                && serde_json::from_slice::<serde_json::Value>(&bytes).ok()?
                    == serde_json::to_value(record).ok()?,
        )
    };
    exact() == Some(true)
}

// Both packagers emit three numeric version components. A different installed
// version is valid, arbitrary receipt text must never become a UI label.
fn valid_version(value: &str) -> bool {
    let mut parts = value.split('.');
    (0..3).all(|_| {
        parts.next().is_some_and(|part| {
            !part.is_empty()
                && part.len() <= 5
                && part.bytes().all(|b| b.is_ascii_digit())
                && (part.len() == 1 || !part.starts_with('0'))
                && part.parse::<u16>().is_ok()
        })
    }) && parts.next().is_none()
}

fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

// Staged files live under a private name, but the receipt always records
// their final destination. Apply the same identity and content checks there.
pub(super) fn verified_payload(dir: &Path, record: &Receipt) -> Option<()> {
    platform::verify(dir, record)
}

struct Scan {
    items: Vec<Existing>,
    complete: bool,
}

// The welcome page may show partial results while a volume is offline.
// An incomplete scan can never authorize a write.
pub(super) fn scan() -> Vec<Existing> {
    enumerate(Duration::from_secs(3)).items
}

pub(super) fn verified_scan() -> Option<Vec<Existing>> {
    let scan = enumerate(Duration::from_secs(12));
    scan.complete.then_some(scan.items)
}

fn enumerate(budget: Duration) -> Scan {
    scan_from(
        Install::suggested().ok().map(|s| s.dir),
        platform::registered,
        budget,
    )
}

fn scan_from(
    default: Option<PathBuf>,
    registered: impl FnOnce(Instant) -> Vec<PathBuf> + Send + 'static,
    budget: Duration,
) -> Scan {
    let deadline = Instant::now() + budget;
    let (send, receive) = mpsc::channel();
    let suggested = default.clone();
    let mut items = Vec::new();
    // A synchronous Launch Services call or an offline volume can stall.
    // Publish the fallback first, and stop spending work once the caller leaves.
    let work = move || {
        let mut seen = HashSet::new();
        for path in suggested
            .into_iter()
            .chain(std::iter::once_with(|| registered(deadline)).flatten())
        {
            if Instant::now() >= deadline {
                return;
            }
            if seen.insert(path.clone())
                && let Some(item) = at(&path)
                && send.send(Some(item)).is_err()
            {
                return;
            }
        }
        if Instant::now() < deadline {
            let _ = send.send(None);
        }
    };
    if thread::Builder::new()
        .name("install-discovery".into())
        .spawn(work)
        .is_err()
    {
        return Scan {
            items,
            complete: false,
        };
    }
    let mut complete = false;
    while let Ok(item) = receive.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        match item {
            Some(found) => items.push(found),
            None => {
                complete = true;
                break;
            }
        }
    }
    // Preserve system order for custom registrations, then the default copy.
    items.sort_by_key(|item| Some(&item.dir) == default.as_ref());
    Scan { items, complete }
}

#[cfg(test)]
mod tests;
