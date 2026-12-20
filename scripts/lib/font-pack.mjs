// A reversible byte permutation for the pinned, unmodified WenKai Regular
// 1.530 TrueType face. Brotli sees similar glyph components together. The
// original long loca offsets remain in the prefix and serve as the only index.
import assert from 'node:assert/strict';
import { brotliDecompressSync } from 'node:zlib';

const size = 25_928_940, loca = 388_648, glyf = 577_996, count = 47_336;

function transpose(input, restore) {
    assert.equal(input.length, size);
    const output = Buffer.alloc(size);
    const font = restore ? output : input;
    let cursor = 0;
    function take(start, length) {
        const end = start + length;
        assert(start >= 0 && end <= size && cursor + length <= size);
        if (restore) input.copy(output, start, cursor, cursor + length);
        else input.copy(output, cursor, start, end);
        cursor += length;
        return end;
    }
    take(0, glyf);
    const offset = n => glyf + font.readUInt32BE(loca + 4 * n);
    const glyphs = [];
    for (let n = 0; n < count; n++) {
        const start = offset(n), end = offset(n + 1);
        if (start === end) continue;
        let pos = take(start, 2);
        const contours = font.readInt16BE(start);
        if (contours < 0) {
            take(pos, end - pos);
            continue;
        }
        assert(contours > 0);
        pos = take(pos, 10 + contours * 2);
        const points = font.readUInt16BE(pos - 4) + 1;
        pos = take(pos, font.readUInt16BE(pos - 2));
        assert(pos <= end);
        glyphs.push({ pos, end, points, x: 0, y: 0 });
    }
    for (const glyph of glyphs) {
        while (glyph.points > 0) {
            glyph.pos = take(glyph.pos, 1);
            const flag = font[glyph.pos - 1];
            if (flag & 8) glyph.pos = take(glyph.pos, 1);
            const run = flag & 8 ? font[glyph.pos - 1] + 1 : 1;
            glyph.points -= run;
            glyph.x += run * (flag & 2 ? 1 : flag & 16 ? 0 : 2);
            glyph.y += run * (flag & 4 ? 1 : flag & 32 ? 0 : 2);
        }
        assert.equal(glyph.points, 0);
    }
    for (const key of ['x', 'y']) {
        for (const glyph of glyphs) glyph.pos = take(glyph.pos, glyph[key]);
    }
    for (const { pos, end } of glyphs) {
        assert(pos <= end && end - pos < 4);
        take(pos, end - pos);
    }
    assert.equal(cursor, offset(count));
    take(cursor, size - cursor);
    return output;
}

export const groupGlyphs = bytes => transpose(bytes, false);
export const unpackFont = bytes => transpose(brotliDecompressSync(bytes, { maxOutputLength: size }), true);
