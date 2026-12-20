//! Decompress only when opening or exporting a license in About.
use anyhow::{Result, ensure};
use std::io::Read;

const NOTICES: &[u8] = include_bytes!("../../assets/THIRD-PARTY.txt.br");
fn unpack() -> Result<String> {
    let mut body = String::new();
    brotli_decompressor::Decompressor::new(NOTICES, 16384)
        .take(4 * 1024 * 1024)
        .read_to_string(&mut body)?;
    ensure!(
        body.len() < 4 * 1024 * 1024 && body.starts_with("LeafNote"),
        crate::i18n::tr("许可数据不完整")
    );
    Ok(body)
}

/// The package builder reserves entry 1 for LeafNote. Use the same copy
/// that ships in the export instead of embedding the license twice.
pub fn project() -> Result<String> {
    let body = unpack()?;
    let text = body
        .split_once("\n[1]\n")
        .and_then(|(_, rest)| rest.split_once("\n[2]\n"))
        .ok_or_else(|| anyhow::anyhow!(crate::i18n::tr("应用许可数据不完整")))?;
    Ok(text.0.trim().to_owned())
}

pub fn export() -> Result<bool> {
    let Some(file) = rfd::FileDialog::new()
        .set_title(crate::i18n::tr("导出全部许可"))
        .set_file_name("LeafNote-LICENSES.txt")
        .add_filter(crate::i18n::tr("文本文档"), &["txt"])
        .save_file()
    else {
        return Ok(false);
    };
    crate::storage::file::new_file(&file, unpack()?.as_bytes())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    #[test]
    fn license_texts_can_be_exported() {
        assert_eq!(
            super::project().unwrap(),
            include_str!("../../LICENSE").replace("\r\n", "\n").trim()
        );
        let notices = super::unpack().unwrap();
        for key in [
            "gpui-kit 1.0.0",
            "Lucide Icons",
            "SIL OPEN FONT LICENSE",
            "pulldown-cmark",
            "Brotli",
            "gpui-component 1.0.0",
        ] {
            assert!(
                notices.to_lowercase().contains(&key.to_lowercase()),
                "notice missing for {key}"
            );
        }
    }
}
