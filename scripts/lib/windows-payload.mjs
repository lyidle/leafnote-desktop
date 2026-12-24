// Compress one native executable. The setup header records its size and digest.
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
const packed = brotliCompressSync(code, { params: {
    [constants.BROTLI_PARAM_QUALITY]: 11,
    [constants.BROTLI_PARAM_LGWIN]: 23,
    [constants.BROTLI_PARAM_SIZE_HINT]: code.length,
}});
const header = Buffer.alloc(52);
header.write('LeafNoteBr03');
header.writeUInt32LE(packed.length, 12);
header.writeUInt32LE(code.length, 16);
createHash('sha256').update(code).digest().copy(header, 20);
writeFileSync(app, code, { flag: 'wx' });
writeFileSync(setup, Buffer.concat([stub, header, packed]), { flag: 'wx' });
console.log('Brotli', code.length, '->', packed.length);
