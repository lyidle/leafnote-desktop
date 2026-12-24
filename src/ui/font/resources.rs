//! Keep packed data in the binary. Inflate straight into the final font
//! buffer without installing fonts, writing a cache or removing glyphs.
use crate::domain::typeface::Typeface;
use std::io::{self, BufReader, Read};

pub(super) fn expand(face: Typeface) -> io::Result<Vec<u8>> {
    let packed: &[u8] = match face {
        Typeface::WenKai => include_bytes!("../../../assets/LXGWWenKai-Regular.packed.br"),
        Typeface::MochiMono => include_bytes!("../../../assets/MochiMono-Regular.otf.br"),
    };
    let mut stream = brotli_decompressor::Decompressor::new(packed, 65536);
    match face {
        Typeface::WenKai => super::glyphs::restore(BufReader::with_capacity(65536, stream)),
        Typeface::MochiMono => {
            let mut font = vec![0; 8_811_632];
            stream.read_exact(&mut font)?;
            if stream.read(&mut [0])? != 0 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            Ok(font)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn full_faces_restore_byte_for_byte() {
        for (face, digest) in [
            (
                Typeface::WenKai,
                "2d73eea94ad808999d90c0000c239a84a33b09d4bc6ab6c5b8bbf1eda8a7fc8b",
            ),
            (
                Typeface::MochiMono,
                "c6d63a03f8b69516ee43544354e96cd364fb19223ff102c73c37225152351826",
            ),
        ] {
            let start = std::time::Instant::now();
            let font = expand(face).unwrap();
            eprintln!("{face:?} {:?} ({} bytes)", start.elapsed(), font.len());
            assert_eq!(format!("{:x}", Sha256::digest(&font)), digest);
            assert_eq!(serde_json::to_value(face).unwrap(), face.id());
        }
    }
}
