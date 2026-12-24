//! Restore the pinned WenKai 1.530 face from its grouped glyph components.
//! Reconstruct in the final font buffer, with no second full-size copy.
use std::io::{self, Read};

const LOCA: usize = 388_648;
const GLYF: usize = 577_996;
const COUNT: usize = 47_336;
const SIZE: usize = 25_928_940;
const INVALID: io::ErrorKind = io::ErrorKind::InvalidData;

struct Glyph<'a> {
    rest: &'a mut [u8],
    points: u16,
    x: u16,
    y: u16,
}

fn take<'a>(src: &mut impl Read, dst: &mut &'a mut [u8], n: usize) -> io::Result<&'a [u8]> {
    let (head, tail) = std::mem::take(dst).split_at_mut_checked(n).ok_or(INVALID)?;
    *dst = tail;
    src.read_exact(head)?;
    Ok(head)
}

pub(super) fn restore(mut src: impl Read) -> io::Result<Vec<u8>> {
    let mut bytes = vec![0; SIZE];
    let (prefix, mut rest) = bytes.split_at_mut(GLYF);
    debug_assert_eq!(GLYF - LOCA, (COUNT + 1) * 4);
    src.read_exact(prefix)?;
    let mut glyphs = Vec::with_capacity(COUNT);
    let mut previous = 0;
    // The original long loca table bounds every write into the glyf table.
    for offset in prefix[LOCA + 4..GLYF].as_chunks::<4>().0 {
        let end = u32::from_be_bytes(*offset) as usize;
        let len = end.checked_sub(previous).ok_or(INVALID)?;
        previous = end;
        if len == 0 {
            continue;
        }
        let (mut body, tail) = rest.split_at_mut_checked(len).ok_or(INVALID)?;
        rest = tail;
        let count = take(&mut src, &mut body, 2)?;
        let count = i16::from_be_bytes([count[0], count[1]]);
        if count < 0 {
            // Composite glyphs are stored verbatim with the headers.
            src.read_exact(body)?;
            continue;
        }
        let n = 10 + 2 * count as usize;
        let head = take(&mut src, &mut body, n)?;
        let last = u16::from_be_bytes([head[n - 4], head[n - 3]]);
        let instructions = u16::from_be_bytes([head[n - 2], head[n - 1]]);
        take(&mut src, &mut body, instructions.into())?;
        glyphs.push(Glyph {
            rest: body,
            points: last.checked_add(1).ok_or(INVALID)?,
            x: 0,
            y: 0,
        });
    }
    for glyph in &mut glyphs {
        let mut left = usize::from(glyph.points);
        let (mut x, mut y) = (0, 0);
        while left > 0 {
            let flags = take(&mut src, &mut glyph.rest, 1)?[0];
            let run = if flags & 8 == 0 {
                1
            } else {
                1 + usize::from(take(&mut src, &mut glyph.rest, 1)?[0])
            };
            left = left.checked_sub(run).ok_or(INVALID)?;
            x += run
                * if flags & 2 != 0 {
                    1
                } else if flags & 16 != 0 {
                    0
                } else {
                    2
                };
            y += run
                * if flags & 4 != 0 {
                    1
                } else if flags & 32 != 0 {
                    0
                } else {
                    2
                };
        }
        glyph.x = x.try_into().map_err(|_| INVALID)?;
        glyph.y = y.try_into().map_err(|_| INVALID)?;
    }
    for glyph in &mut glyphs {
        take(&mut src, &mut glyph.rest, glyph.x.into())?;
    }
    for glyph in &mut glyphs {
        take(&mut src, &mut glyph.rest, glyph.y.into())?;
    }
    for glyph in glyphs {
        if glyph.rest.len() >= 4 {
            return Err(INVALID.into());
        }
        src.read_exact(glyph.rest)?;
    }
    src.read_exact(rest)?;
    if src.read(&mut [0; 1])? != 0 {
        return Err(INVALID.into());
    }
    Ok(bytes)
}
