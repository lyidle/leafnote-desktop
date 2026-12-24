// Offline by default. Pass --pack and a directory containing the two
// pinned originals to reproduce the resources. Never subset a user font.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { brotliCompressSync, brotliDecompressSync, constants } from 'node:zlib';
import { groupGlyphs, unpackFont } from '../lib/font-pack.mjs';

const faces = [
    {
        file: 'LXGWWenKai-Regular.ttf', packed: 'LXGWWenKai-Regular.packed.br',
        sha: '2d73eea94ad808999d90c0000c239a84a33b09d4bc6ab6c5b8bbf1eda8a7fc8b',
        group: groupGlyphs, unpack: unpackFont, window: 23,
    },
    {
        file: 'MochiMono-Regular.otf', packed: 'MochiMono-Regular.otf.br',
        sha: 'c6d63a03f8b69516ee43544354e96cd364fb19223ff102c73c37225152351826',
        group: bytes => bytes,
        unpack: bytes => brotliDecompressSync(bytes, { maxOutputLength: 8_811_632 }),
        window: 24,
    },
];
const [, , mode, directory] = process.argv;
assert(!mode || mode === '--harmony' || (mode === '--pack' && directory),
    'Usage: node scripts/package/fonts.mjs [--harmony | --pack folder]');
const digest = data => createHash('sha256').update(data).digest('hex');
const outputs = faces.map(face => {
    const url = new URL('../../assets/' + face.packed, import.meta.url);
    let data;
    if (mode === '--pack') {
        const original = readFileSync(join(directory, face.file));
        assert.equal(digest(original), face.sha, face.file);
        data = brotliCompressSync(face.group(original), { params: {
            [constants.BROTLI_PARAM_QUALITY]: 11,
            [constants.BROTLI_PARAM_LGWIN]: face.window,
            [constants.BROTLI_PARAM_SIZE_HINT]: original.length,
        }});
    } else {
        data = readFileSync(url);
    }
    const bytes = face.unpack(data);
    assert.equal(digest(bytes), face.sha, face.packed);
    console.log(face.file, data.length, '->', bytes.length, 'bytes, SHA-256 OK');
    return { url, data, file: face.file, bytes };
});
if (mode === '--pack') for (const { url, data } of outputs) writeFileSync(url, data);

if (mode === '--harmony') {
    const raw = new URL('../../harmony/entry/src/main/resources/rawfile/', import.meta.url);
    mkdirSync(raw, {recursive: true});
    for (const { file, bytes, data } of outputs) {
        const target = new URL(file.replace(/\.(ttf|otf)$/, '.br'), raw);
        const matches = compressed => {
            try {
                return brotliDecompressSync(compressed, {maxOutputLength: bytes.length}).equals(bytes);
            } catch { return false; }
        };
        if (existsSync(target) && matches(readFileSync(target))) continue;
        // The native ArkUI bridge expects a plain Brotli stream, without a glyph permutation.
        const packed = file.endsWith('.otf') ? data : brotliCompressSync(bytes, { params: {
            [constants.BROTLI_PARAM_QUALITY]: 11,
            [constants.BROTLI_PARAM_LGWIN]: 23,
            [constants.BROTLI_PARAM_SIZE_HINT]: bytes.length,
        }});
        assert(matches(packed), file);
        writeFileSync(target, packed);
    }
    for (const file of ['OFL-LXGW.txt', 'OFL-Mochi.txt']) {
        const name = file === 'OFL-Mochi.txt' ? 'OFL.txt' : file;
        writeFileSync(new URL(name, raw), readFileSync(new URL('../../assets/' + file, import.meta.url)));
    }
}
