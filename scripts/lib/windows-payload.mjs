// Package only the selected architecture. The full font is already compressed,
// so copy its stream once and keep it out of both PE memory maps.
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { brotliCompressSync, constants } from 'node:zlib';
import assert from 'node:assert/strict';
import { mappedFileEnd } from './windows-verify.mjs';

const [source, launcher, app, setup] = process.argv.slice(2);
const code = readFileSync(source);
const stub = readFileSync(launcher);
assert.equal(mappedFileEnd(code), code.length, 'Expected a fresh application build');
assert.equal(mappedFileEnd(stub), stub.length, 'Expected a fresh setup build');
const font = Buffer.concat([
    Buffer.from('LeafNoteFont'),
    readFileSync(new URL('../../assets/LXGWWenKai-Regular.packed.br', import.meta.url)),
]);
assert(!code.includes(font.subarray(12)), 'The main program has a duplicate font');
const exe = Buffer.concat([code, font]);
const packed = brotliCompressSync(code, { params: {
    [constants.BROTLI_PARAM_QUALITY]: 11,
    [constants.BROTLI_PARAM_LGWIN]: 23,
    [constants.BROTLI_PARAM_SIZE_HINT]: code.length,
}});
const header = Buffer.alloc(56);
header.write('LeafNoteBr02');
header.writeUInt32LE(packed.length, 12);
header.writeUInt32LE(exe.length, 16);
header.writeUInt32LE(font.length, 20);
createHash('sha256').update(exe).digest().copy(header, 24);
writeFileSync(app, exe, { flag: 'wx' });
writeFileSync(setup, Buffer.concat([stub, header, packed, font]), { flag: 'wx' });
console.log('Brotli', code.length, '->', packed.length, 'plus font', font.length);
