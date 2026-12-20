// The setup UI, main window and sticky use the same signed app bytes.
// Check the built program itself. A source-file hash alone cannot catch an
// accidental duplicate resource or a stale application in the archive.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { brotliDecompressSync } from 'node:zlib';
import { createHash } from 'node:crypto';

import { catalog } from './catalog.mjs';
import { unpackFont } from './font-pack.mjs';

export function verifyFont(bytes) {
    assert.equal(createHash('sha256').update(bytes).digest('hex'),
        '2d73eea94ad808999d90c0000c239a84a33b09d4bc6ab6c5b8bbf1eda8a7fc8b');
}

const targets = {
    'windows-x64': 'Windows x64',
    'windows-x86': 'Windows x86 · 32 位',
    'windows-arm64': 'Windows ARM64',
    'macos-arm64': 'macOS · Apple 芯片',
    'macos-x86_64': 'macOS · Intel',
};

export function checkEmbeddedAssets(program, { target, metalSource = false }) {
    const binary = readFileSync(program);
    assert(Object.hasOwn(targets, target), 'Unknown application target');
    assert(binary.includes(targets[target]), 'Missing architecture label for ' + target);
    for (const [file, key] of [['launcher.tsv', '墨页安装向导'], ['settings.tsv', '界面语言']]) {
        for (const text of catalog(file)(key)) {
            assert(binary.includes(text), 'Missing translated text ' + text);
        }
    }
    const check = path => {
        const data = readFileSync(new URL('../../' + path, import.meta.url));
        const at = binary.indexOf(data);
        assert(at >= 0, 'Missing or stale resource ' + path);
        assert.equal(binary.indexOf(data, at + 1), -1, 'Duplicate resource ' + path);
        return binary.subarray(at, at + data.length);
    };
    const font = unpackFont(check('assets/LXGWWenKai-Regular.packed.br'));
    verifyFont(font);
    check('assets/OFL.txt');
    const notices = brotliDecompressSync(check('assets/THIRD-PARTY.txt.br')).toString('utf8');
    const project = readFileSync(new URL('../../LICENSE', import.meta.url), 'utf8').replace(/\r\n/g,'\n').trim();
    assert(notices.includes('\n[1]\n' + project + '\n'), 'Missing LeafNote license');
    for (const label of ['LeafNote · GPL-3.0-only', 'Lucide Icons', 'gpui-kit 1.0.0', 'LXGW WenKai Regular 1.530', 'SIL OPEN FONT LICENSE']) {
        assert(notices.includes(label), 'Missing notice ' + label);
    }
    if (metalSource) {
        const shader = check('target/apple-cross/shaders/stitched_shaders.metal').toString('utf8');
        assert(shader.includes('quad_vertex(') && shader.includes('quad_fragment('), 'Missing Metal shader entry points');
    }
}
