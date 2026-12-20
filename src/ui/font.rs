mod glyphs;
use crate::i18n::tr;
use anyhow::Result;
use gpui_kit::{App, component::Theme};
use std::{borrow::Cow, io::Read};
pub const FAMILY: &str = "LXGW WenKai";
pub const LICENSE: &str = include_str!("../../assets/OFL.txt");
const PACKED: &[u8] = include_bytes!("../../assets/LXGWWenKai-Regular.packed.br");
// A Windows release keeps the compressed face in the same file but beyond
// the mapped PE image. The location is independent of a later signature.
#[cfg(windows)]
fn from_package(mut file: std::fs::File) -> Result<impl Read> {
    use anyhow::Context as _;
    use std::io::{Seek, SeekFrom};
    let at = crate::packed::pe::offset(&mut file, None).context(tr("找不到程序内的字体资源"))?;
    let len = PACKED.len() as u64;
    anyhow::ensure!(
        file.metadata()?.len() >= at + 12 + len,
        tr("字体资源不完整")
    );
    file.seek(SeekFrom::Start(at))?;
    let mut header = [0; 12];
    file.read_exact(&mut header)?;
    anyhow::ensure!(&header == b"LeafNoteFont", tr("缺少内置字体资源"));
    Ok(file.take(len))
}

fn compressed() -> Result<Box<dyn Read>> {
    #[cfg(windows)]
    if cfg!(all(
        feature = "packed-setup",
        not(debug_assertions),
        not(test)
    )) {
        let file = std::fs::File::open(std::env::current_exe()?)?;
        return Ok(Box::new(from_package(file)?));
    }
    Ok(crate::packed::stream(PACKED))
}

fn expand() -> Result<Vec<u8>> {
    use anyhow::Context as _;
    use std::io::BufReader;
    let source = BufReader::with_capacity(256 * 1024, compressed()?);
    let font = brotli_decompressor::Decompressor::new(source, 65536);
    glyphs::restore(BufReader::with_capacity(65536, font)).context(tr("内置字体长度错误"))
}
pub fn init(cx: &mut App) -> Result<()> {
    cx.text_system().add_fonts(vec![Cow::Owned(expand()?)])?;
    gpui_kit::init(cx);
    gpui_kit::component::set_locale(crate::i18n::tag());
    apply(cx);
    Ok(())
}
pub fn apply(cx: &mut App) {
    Theme::update(cx, |t| {
        t.font_family = FAMILY.into();
        t.mono_font_family = FAMILY.into();
    });
}
#[cfg(test)]
mod tests {
    #[cfg(windows)]
    #[test]
    fn package_font_is_bounded_and_ignores_trailing_data() -> anyhow::Result<()> {
        use std::io::{Read, Seek, SeekFrom, Write};
        let mut exe = std::fs::File::open(std::env::current_exe()?)?;
        let mut sample = tempfile::tempfile()?;
        std::io::copy(&mut (&mut exe).take(4096), &mut sample)?;
        sample.rewind()?;
        let end = crate::packed::pe::offset(&mut sample, None).unwrap();
        assert!(end >= 4096 && end <= exe.metadata()?.len());
        sample.seek(SeekFrom::Start(end))?;
        sample.write_all(b"LeafNoteFont")?;
        sample.write_all(&super::PACKED[..16])?;
        sample.rewind()?;
        assert!(super::from_package(sample.try_clone()?).is_err());
        sample.seek(SeekFrom::End(0))?;
        sample.write_all(&super::PACKED[16..])?;
        sample.write_all(b"signature-placeholder")?;
        sample.rewind()?;
        let mut read = Vec::new();
        super::from_package(sample.try_clone()?)?.read_to_end(&mut read)?;
        assert_eq!(read, super::PACKED);
        sample.seek(SeekFrom::Start(end))?;
        sample.write_all(b"!")?;
        sample.rewind()?;
        assert!(super::from_package(sample).is_err());
        Ok(())
    }

    #[test]
    fn original_regular_face_unchanged() {
        use sha2::{Digest, Sha256};
        assert_eq!(
            format!("{:x}", Sha256::digest(super::expand().unwrap())),
            "2d73eea94ad808999d90c0000c239a84a33b09d4bc6ab6c5b8bbf1eda8a7fc8b"
        );
        assert!(super::LICENSE.contains("SIL OPEN FONT LICENSE"));
    }
}
