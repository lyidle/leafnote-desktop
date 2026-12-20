//! Locate a resource without scanning the executable. Ordinary embedded
//! resources have a static slice fallback. Windows packages can also place
//! large read-only data after the last PE section, outside the mapped image.
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
};

#[cfg(windows)]
pub(crate) mod pe;

#[cfg(windows)]
fn offset(file: &mut File, packed: &[u8]) -> Option<u64> {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    // A null module name obtains the current executable base. This handle
    // is borrowed and is only used for integer address arithmetic.
    let base = unsafe { GetModuleHandleW(std::ptr::null()) };
    if base.is_null() {
        return None;
    }
    let rva = (packed.as_ptr() as usize).checked_sub(base as usize)?;
    pe::offset(file, Some((rva, packed.len())))
}

#[cfg(target_os = "macos")]
fn offset(_: &mut File, packed: &[u8]) -> Option<u64> {
    unsafe extern "C" {
        fn _dyld_get_image_header(index: u32) -> *const std::ffi::c_void;
    }
    // A thin Mach-O normally stores static bytes in the __TEXT segment
    // starting at file offset 0. This is a hint, validated by locate().
    // No pointer returned by dyld is dereferenced.
    let base = unsafe { _dyld_get_image_header(0) };
    Some((packed.as_ptr() as usize).checked_sub(base as usize)? as u64)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn offset(_: &mut File, _: &[u8]) -> Option<u64> {
    None
}

fn locate(mut file: File, packed: &[u8]) -> Option<io::Take<File>> {
    let start = offset(&mut file, packed)?;
    let len = packed.len() as u64;
    if start.checked_add(len)? > file.metadata().ok()?.len() {
        return None;
    }
    let mut sample = [0u8; 48];
    for pos in [0, packed.len().checked_sub(sample.len())?] {
        file.seek(SeekFrom::Start(start + pos as u64)).ok()?;
        file.read_exact(&mut sample).ok()?;
        if packed[pos..pos + sample.len()] != sample {
            return None;
        }
    }
    file.seek(SeekFrom::Start(start)).ok()?;
    Some(file.take(len))
}

pub fn stream(data: &'static [u8]) -> Box<dyn Read> {
    match std::env::current_exe()
        .ok()
        .and_then(|p| File::open(p).ok())
        .and_then(|f| locate(f, data))
    {
        Some(r) => Box::new(r),
        None => Box::new(data),
    }
}

#[cfg(all(test, any(windows, target_os = "macos")))]
mod tests {
    use super::*;

    #[test]
    fn current_executable_streams_exact_interior_ranges() -> anyhow::Result<()> {
        let font = include_bytes!("../assets/LXGWWenKai-Regular.packed.br");
        for start in [0, 95, 65535, 65536, font.len() - 128] {
            let bytes = &font[start..start + 128];
            let exe = File::open(std::env::current_exe()?)?;
            let mut result = vec![];
            locate(exe, bytes)
                .expect("resource inside the executable")
                .read_to_end(&mut result)?;
            assert_eq!(result, bytes);
        }
        Ok(())
    }

    #[test]
    fn unrelated_data_cannot_select_a_file_region() -> anyhow::Result<()> {
        let exe = File::open(std::env::current_exe()?)?;
        let bytes = vec![88u8; 512];
        assert!(locate(exe, &bytes).is_none());
        Ok(())
    }
}
