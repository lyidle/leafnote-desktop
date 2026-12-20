//! Read the PE32 or PE32+ section table. With an RVA, return the matching file
//! offset. Without one, return the first byte outside the mapped sections.
//! This stays valid if a signature is subsequently appended to the file.
use std::{fs::File, io::Read};

pub(crate) fn offset(file: &mut File, mapped: Option<(usize, usize)>) -> Option<u64> {
    let mut header = [0u8; 4096];
    file.read_exact(&mut header).ok()?;
    if &header[..2] != b"MZ" {
        return None;
    }
    let u16_at =
        |n: usize| Some(u16::from_le_bytes(header.get(n..n + 2)?.try_into().ok()?) as usize);
    let u32_at =
        |n: usize| Some(u32::from_le_bytes(header.get(n..n + 4)?.try_into().ok()?) as usize);
    let pe = u32_at(0x3c)?;
    if pe > header.len() - 24 || header.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    // IMAGE_SECTION_HEADER is the same for PE32 and PE32+. Read from disk,
    // not from an unchecked memory pointer.
    let first = pe + 24 + u16_at(pe + 20)?;
    let mut end = 0;
    for i in 0..u16_at(pe + 6)? {
        let section = first + i * 40;
        let raw_size = u32_at(section + 16)?;
        let raw_start = u32_at(section + 20)? as u64;
        if let Some((rva, bytes)) = mapped
            && let Some(delta) = rva.checked_sub(u32_at(section + 12)?)
            && delta.checked_add(bytes)? <= raw_size
        {
            return Some(raw_start + delta as u64);
        }
        end = end.max(raw_start + raw_size as u64);
    }
    (mapped.is_none() && end > 0).then_some(end)
}
