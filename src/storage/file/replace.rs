//! A Windows reader that omitted FILE_SHARE_DELETE temporarily prevents
//! atomic replacement. Never truncate the original or silently overwrite a
//! newer revision if another writer changed it while our worker was waiting.
use super::*;
use std::time::Duration;
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION,
};

fn recheck(dest: &Path, original: &Slice) -> Result<()> {
    ensure!(Stamp::read(dest)? == original.stamp, Message::new(CHANGED));
    let mut input = File::open(dest)?;
    ensure!(
        !input.metadata()?.permissions().readonly(),
        Message::new("文件为只读，请另存副本")
    );
    input.seek(SeekFrom::Start(original.start.byte))?;
    let mut hash = Sha256::new();
    let size = std::io::copy(&mut input.take(original.size()), &mut hash)?;
    ensure!(
        size == original.size()
            && <[u8; 32]>::from(hash.finalize()) == original.checksum
            && Stamp::read(dest)? == original.stamp,
        Message::new(CHANGED)
    );
    Ok(())
}

// Called by the document save worker, never by the UI settings writer.
// Reuse the already flushed temporary file even for large, paged documents.
pub(super) fn note(
    mut temp: NamedTempFile,
    dest: &Path,
    original: &Slice,
    mut wait: impl FnMut(Duration),
) -> Result<()> {
    let mut delays = [15, 35, 75, 150].into_iter();
    loop {
        let failure = match temp.persist(dest) {
            Ok(_) => return Ok(()),
            Err(failure) => failure,
        };
        let code = failure.error.raw_os_error().map(|n| n as u32);
        if matches!(
            code,
            Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION)
        ) && let Some(ms) = delays.next()
        {
            temp = failure.file;
            wait(Duration::from_millis(ms));
            recheck(dest, original)?;
        } else {
            return Err(failure.error)
                .with_context(|| Message::new("无法替换原文件，请检查文件占用和写入权限"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    fn staged(dest: &Path) -> Result<(Slice, NamedTempFile, File)> {
        fs::write(dest, "first")?;
        let original = read(dest, Start::default(), None, None)?.slice;
        let mut temp = in_folder(dest)?;
        temp.write_all("笔记🍀".as_bytes())?;
        temp.as_file().sync_all()?;
        let reader = File::options().read(true).share_mode(1).open(dest)?;
        Ok((original, temp, reader))
    }

    #[test]
    fn short_reader_does_not_break_autosave() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("short.md");
        let (slice, temp, reader) = staged(&path)?;
        let mut guard = Some(reader);
        note(temp, &path, &slice, |_| drop(guard.take()))?;
        assert!(guard.is_none());
        assert_eq!(fs::read_to_string(path)?, "笔记🍀");
        Ok(())
    }

    #[test]
    fn a_same_stamp_edit_during_backoff_is_not_lost() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("conflict.md");
        let (slice, temp, reader) = staged(&path)?;
        let mut guard = Some(reader);
        let error = note(temp, &path, &slice, |_| {
            drop(guard.take());
            fs::write(&path, "other").unwrap();
            File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(slice.stamp.modified)
                .unwrap();
            assert_eq!(Stamp::read(&path).unwrap(), slice.stamp);
        })
        .unwrap_err();
        assert_eq!(error.to_string(), CHANGED);
        assert_eq!(fs::read_to_string(path)?, "other");
        Ok(())
    }

    #[test]
    fn persistent_reader_keeps_original_and_bounds_retries() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("busy.md");
        let (slice, temp, _reader) = staged(&path)?;
        let mut waited = Duration::ZERO;
        assert!(note(temp, &path, &slice, |delay| waited += delay).is_err());
        assert_eq!(waited, Duration::from_millis(275));
        assert_eq!(fs::read_to_string(path)?, "first");
        assert_eq!(fs::read_dir(dir.path())?.count(), 1);
        Ok(())
    }
}
