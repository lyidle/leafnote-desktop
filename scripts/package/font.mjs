// Optional reproducible update. Normal builds use the pinned, compressed asset.
import { readFileSync, writeFileSync } from 'node:fs';
import { verifyFont } from '../lib/embedded.mjs';
import { brotliCompressSync, constants } from 'node:zlib';
import { groupGlyphs, unpackFont } from '../lib/font-pack.mjs';

const file = new URL('../../assets/LXGWWenKai-Regular.packed.br', import.meta.url);
if (process.argv[2]) {
    const source = readFileSync(process.argv[2]);
    verifyFont(source);
    const bytes = brotliCompressSync(groupGlyphs(source), {
        params: {
            [constants.BROTLI_PARAM_QUALITY]: 11,
            [constants.BROTLI_PARAM_LGWIN]: 22,
            [constants.BROTLI_PARAM_SIZE_HINT]: source.length,
        },
    });
    verifyFont(unpackFont(bytes));
    console.log({ original: source.length, brotli: bytes.length });
    writeFileSync(file, bytes);
}
const compressed = readFileSync(file);
verifyFont(unpackFont(compressed));
console.log('LXGW WenKai Regular v1.530 verified ·', compressed.length, 'bytes');
