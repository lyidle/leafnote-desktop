use super::{NAME, Receipt};
use crate::installer::{deploy, executable, files, uninstaller, windows};
use std::{
    ffi::OsString,
    fs::File,
    io::{BufRead, Read},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
};
use winreg::{
    RegKey, RegValue,
    enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY, REG_SZ},
    types::FromRegValue,
};

const KEYS: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

fn location(name: &str, value: &RegValue) -> Option<PathBuf> {
    if value.vtype != REG_SZ
        || value.bytes.len() > 65536
        || !value.bytes.len().is_multiple_of(2)
        || !value.bytes.ends_with(&[0, 0])
    {
        return None;
    }
    let dir = PathBuf::from(OsString::from_reg_value(value).ok()?);
    (dir.is_absolute()
        && dir.file_name()? == NAME
        && windows::registry_path(&executable(&dir))
            .eq_ignore_ascii_case(&format!(r"{KEYS}\{name}")))
    .then_some(dir)
}

pub(super) fn registered(deadline: std::time::Instant) -> Vec<PathBuf> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let prefix = format!("{NAME}-");
    let mut dirs = Vec::new();
    for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
        if std::time::Instant::now() >= deadline {
            break;
        }
        let Ok(keys) = user.open_subkey_with_flags(KEYS, KEY_READ | view) else {
            continue;
        };
        for name in keys
            .enum_keys()
            .take_while(|_| std::time::Instant::now() < deadline)
            .filter_map(Result::ok)
        {
            if !name
                .get(..prefix.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(&prefix))
            {
                continue;
            }
            let Ok(key) = keys.open_subkey_with_flags(&name, KEY_READ | view) else {
                continue;
            };
            let Ok(value) = key.get_raw_value("InstallLocation") else {
                continue;
            };
            if let Some(dir) = location(&name, &value) {
                dirs.push(dir);
            }
        }
    }
    dirs
}

pub(super) fn verify(dir: &Path, record: &Receipt) -> Option<()> {
    let program = executable(dir);
    let helper = uninstaller(dir);
    for (file, launcher) in [(&helper, true), (&program, false)] {
        let size = files::regular(file).ok()??.len();
        if size > 128 * 1024 * 1024
            || (launcher && size > 1024 * 1024)
            || crate::packed::pe::offset(&mut File::open(file).ok()?, None)? > size
            || !identity(file, &record.version, launcher)?
        {
            return None;
        }
    }
    let embedded = std::fs::read(helper).ok()?;
    paired(File::open(&program).ok()?, &embedded)?;
    (deploy::hash(&program).ok()? == record.sha256).then_some(())
}

// deploy::copy_binary writes these exact bytes out of the installed program.
// Its receipt covers the program including this payload, across versions and
// architectures. Keep only enough overlap to catch a match across two reads.
fn paired(mut program: impl Read, launcher: &[u8]) -> Option<()> {
    let rest = launcher.strip_prefix(b"M")?;
    if rest.is_empty() {
        return None;
    }
    let mut block = vec![0; 256 * 1024 + rest.len()];
    let mut keep = 0;
    loop {
        let n = program.read(&mut block[keep..]).ok()?;
        if n == 0 {
            return None;
        }
        let end = keep + n;
        let mut remaining = &block[..end];
        while remaining.len() >= launcher.len() {
            remaining.skip_until(b'M').ok()?;
            if remaining.starts_with(rest) {
                return Some(());
            }
        }
        keep = rest.len().min(end);
        block.copy_within(end - keep..end, 0);
    }
}

// Read VERSIONINFO as data. Comparing against this installer's embedded
// launcher would miss real copies of another architecture or version.
fn identity(path: &Path, version: &str, launcher: bool) -> Option<bool> {
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: wide is terminated and the unused handle output is optional.
    let size = unsafe { GetFileVersionInfoSizeW(wide.as_ptr(), std::ptr::null_mut()) };
    if size == 0 || size > 1024 * 1024 {
        return None;
    }
    let mut data = vec![0u32; (size as usize).div_ceil(4)];
    // SAFETY: data is DWORD aligned and has at least size writable bytes.
    if unsafe { GetFileVersionInfoW(wide.as_ptr(), 0, size, data.as_mut_ptr().cast()) } == 0 {
        return None;
    }
    // Query lengths count bytes for Translation, but UTF-16 units for strings.
    // Only form slices inside our own buffer, even for a damaged resource.
    let query = |key: &str, unit: usize| {
        let key: Vec<u16> = key.encode_utf16().chain([0]).collect();
        let mut ptr = std::ptr::null_mut();
        let mut len = 0;
        // SAFETY: data remains live for each query and the returned view.
        if unsafe { VerQueryValueW(data.as_ptr().cast(), key.as_ptr(), &mut ptr, &mut len) } == 0
            || ptr.is_null()
        {
            return None;
        }
        let start = ptr.addr().checked_sub(data.as_ptr().addr())?;
        let bytes = (len as usize).checked_mul(unit)?;
        if !start.is_multiple_of(2)
            || !bytes.is_multiple_of(2)
            || start.checked_add(bytes)? > size as usize
        {
            return None;
        }
        // SAFETY: the aligned range above lies in fully initialized storage.
        Some(unsafe {
            std::slice::from_raw_parts(data.as_ptr().cast::<u16>().add(start / 2), bytes / 2)
        })
    };
    let [language, page, ..] = query(r"\VarFileInfo\Translation", 1)? else {
        return None;
    };
    let field = |name: &str| {
        let text = query(
            &format!(r"\StringFileInfo\{language:04x}{page:04x}\{name}"),
            2,
        )?;
        String::from_utf16(text.strip_suffix(&[0])?).ok()
    };
    Some(
        field("CompanyName")? == NAME
            && field("FileVersion")? == version
            && if launcher {
                field("OriginalFilename")? == "Uninstall.exe"
            } else {
                field("ProductName")? == field("FileDescription")?
            },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use winreg::types::ToRegValue;

    #[test]
    fn pairs_the_exact_launcher_even_across_read_boundaries() {
        let helper = b"MZ-versioned-launcher";
        let mut exe = vec![0; 256 * 1024 + 3];
        exe.extend_from_slice(helper);
        assert!(paired(exe.as_slice(), helper).is_some());
        assert!(paired(exe.as_slice(), b"MZ-versioned-imposter").is_none());
        assert!(paired(&exe[..exe.len() - 1], helper).is_none());
    }

    #[test]
    fn location_must_belong_to_the_exact_registered_copy() {
        let dir = Path::new(r"D:\音楽 café").join(NAME);
        let key = windows::registry_path(&executable(&dir));
        let name = key.rsplit('\\').next().unwrap();
        let value = dir.as_os_str().to_reg_value();
        assert_eq!(location(name, &value), Some(dir));
        assert!(location("foreign", &value).is_none());
        let other = Path::new(r"D:\other").join(NAME);
        assert!(location(name, &other.as_os_str().to_reg_value()).is_none());
        assert!(location(name, &1u32.to_reg_value()).is_none());
    }
}
