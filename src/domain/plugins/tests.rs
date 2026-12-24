use super::*;

#[test]
fn subscriptions_pin_the_source_and_never_enable_a_new_plugin() -> Result<()> {
    let mut r = Registry::default();
    let mut p = parse(BUNDLED, false)?.remove(0);
    let id = p.id.clone();
    assert!(p.matches(&format!("{} {}", p.author, p.name)));
    r.change(Change::Subscribe(p.clone()))?;
    assert!(r.active(&id).is_none());
    r.change(Change::Toggle(id.clone()))?;
    assert_eq!(r.active(&id), Some(&p));
    assert!(r.change(Change::Subscribe(p.clone())).is_err());
    p.version += 1;
    p.local = true;
    assert!(r.change(Change::Subscribe(p.clone())).is_err());
    p.local = false;
    r.change(Change::Subscribe(p.clone()))?;
    let mut restored: Registry = serde_json::from_str(&serde_json::to_string(&r)?)?;
    assert_eq!(restored.active(&id), Some(&p));
    restored.change(Change::Remove(id))?;
    assert!(restored.entries().is_empty());
    Ok(())
}

#[test]
fn malformed_catalogs_are_rejected_as_a_unit() -> Result<()> {
    let row = BUNDLED.lines().nth(1).unwrap();
    assert!(parse(&format!("{BUNDLED}{row}\n"), true).is_err());
    assert!(parse(&BUNDLED.replace("\t1\t", "\t-1\t"), true).is_err());
    let mut p = parse(BUNDLED, true)?.remove(0);
    p.id = "../plugin".into();
    assert!(p.validate().is_err());
    p.id = "author.name".into();
    p.content = "![embed](file:///tmp/test)".into();
    assert!(p.validate().is_err());
    p.kind = "command".into();
    assert!(p.validate().is_err());
    let file = tempfile::NamedTempFile::new()?;
    std::fs::write(file.path(), BUNDLED.replace('\n', "\r\n"))?;
    assert!(load(Some(file.path().into()))?[0].local);
    std::fs::write(file.path(), vec![0; LIMIT + 1])?;
    assert!(load(Some(file.path().into())).is_err());
    Ok(())
}

#[test]
fn only_the_same_author_and_origin_can_replace_a_subscription() -> Result<()> {
    let mut r = Registry::default();
    let mut candidate = parse(BUNDLED, false)?.remove(0);
    assert!(!r.conflicts(&candidate));
    r.change(Change::Subscribe(candidate.clone()))?;
    candidate.version += 1;
    assert!(!r.conflicts(&candidate));
    let mut local = candidate.clone();
    local.local = true;
    assert!(r.conflicts(&local));
    assert!(r.change(Change::Subscribe(local)).is_err());
    candidate.author.push_str(" Studio");
    assert!(r.conflicts(&candidate));
    assert!(r.change(Change::Subscribe(candidate.clone())).is_err());
    r.change(Change::Remove(candidate.id.clone()))?;
    assert!(!r.conflicts(&candidate));
    r.change(Change::Subscribe(candidate))?;
    Ok(())
}
