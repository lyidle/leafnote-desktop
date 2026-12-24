use super::*;

#[test]
fn subscription_round_trip_and_source_isolation() -> Result<()> {
    let mut p = Portal::default();
    assert_eq!(p.request("load", registry::BUNDLED, "", 0)?, "1");
    let id = p.feed[0].id.clone();
    assert_eq!(p.request("subscribe", &id, "", 0)?, "1");
    assert_eq!(p.request("apply", &id, "", 0)?, "");
    assert_eq!(p.request("toggle", &id, "", 0)?, "1");
    let body = p.request("apply", &id, "2026-12-23 20:00", 0)?;
    assert!(!body.is_empty());
    let saved = p.request("snapshot", "", "", 0)?;
    let local = registry::BUNDLED.replace("\t1\t", "\t2\t");
    assert_eq!(p.request("load", &local, "", 1)?, "1");
    let discovery = p.request("list", "", "", 0)?;
    let row: Vec<_> = discovery.lines().next().unwrap().split('\t').collect();
    assert_eq!(&row[8..], &["0", "0", "0", "1"]);
    assert!(p.request("list", "", "", 1)?.ends_with("\t1\t1\t0\t0"));
    assert_eq!(p.request("subscribe", &id, "", 1)?, "0");
    assert_eq!(p.request("remove", &id, "", 0)?, "1");
    assert_eq!(p.request("restore", &saved, "", 0)?, "1");
    assert_eq!(p.request("apply", &id, "2026-12-23 20:00", 0)?, body);
    assert_eq!(p.request("list", "", "", 1)?.split('\t').count(), 12);
    Ok(())
}

#[test]
fn ffi_owns_and_releases_results() {
    let ptr = unsafe { ffi::app_request(c"list".as_ptr(), c"".as_ptr(), c"".as_ptr(), 0) };
    assert!(!ptr.is_null());
    assert_eq!(unsafe { std::ffi::CStr::from_ptr(ptr) }.to_bytes(), b"");
    unsafe {
        ffi::app_release(ptr);
    }
}

#[test]
fn all_escaped_templates_survive_a_disk_round_trip() -> Result<()> {
    let mut portal = Portal::default();
    let mut item = registry::parse(registry::BUNDLED, true)?.remove(0);
    item.content = "\"".repeat(8192);
    for n in 0..64 {
        item.id = format!("fixture.note-{n}");
        portal.installed.change(Change::Subscribe(item.clone()))?;
    }
    let saved = portal.request("snapshot", "", "", 0)?;
    assert!(saved.len() > 1024 * 1024 && saved.len() <= SNAPSHOT_LIMIT);
    let mut other = Portal::default();
    assert_eq!(other.request("restore", &saved, "", 0)?, "1");
    assert_eq!(other.installed.entries(), portal.installed.entries());
    let oversized = saved + &" ".repeat(SNAPSHOT_LIMIT);
    assert_eq!(other.request("restore", &oversized, "", 0)?, "0");
    assert_eq!(other.installed.entries(), portal.installed.entries());
    Ok(())
}
