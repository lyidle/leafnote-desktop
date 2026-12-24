// Offline checks for the files users receive in the source archive.
import assert from 'node:assert/strict';
import { readFileSync, realpathSync } from 'node:fs';
import { dirname, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { brotliDecompressSync } from 'node:zlib';

const root = realpathSync(fileURLToPath(new URL('../../', import.meta.url)));
const load = file => readFileSync(resolve(root, file), 'utf8').replaceAll('\r\n', '\n');
const readers = ['README.md', 'docs/README_EN.md', 'docs/README_JA.md'];
const pages = [...readers, 'AGENTS.md', 'docs/build.md', 'docs/performance.md', 'docs/plugins.md', 'sourcemap/INDEX.md'];
const gpl = load('LICENSE').trim();
assert(gpl.includes('GNU GENERAL PUBLIC LICENSE') && gpl.includes('Version 3, 29 June 2007'));
assert(load('Cargo.toml').includes('license = "GPL-3.0-only"'));
const notices = brotliDecompressSync(readFileSync(resolve(root, 'assets/THIRD-PARTY.txt.br'))).toString();
assert(notices.includes('\n[1]\n' + gpl + '\n'), 'The offline license must match LICENSE');

let links = 0;
const images = new Set();
for (const file of pages) {
    const text = load(file);
    const targets = new Set();
    const refs = /\]\(([^\s)]+)(?: "[^"]*")?\)|(?:href|src)="([^"]+)"/g;
    for (const [, markdown, html] of text.matchAll(refs)) {
        const link = markdown ?? html;
        if (/^(https?:|mailto:)/i.test(link)) continue;
        const [name, anchor] = link.split('#');
        const path = realpathSync(resolve(root, name ? dirname(file) : '', name || file));
        const local = relative(root, path).split(sep).join('/');
        assert(path.startsWith(root + sep), file + ' links outside the project');
        if (anchor) {
            const headings = Array.from(load(local).matchAll(/^#+ (.+)$/gm), match =>
                match[1].toLowerCase().replace(/[^\p{L}\p{N} _-]/gu, '').replaceAll(' ', '-'));
            assert(headings.includes(decodeURIComponent(anchor)), file + ' # ' + anchor);
        }
        if (/\.(png|svg)$/.test(local)) {
            const bytes = readFileSync(path);
            if (local.endsWith('.png')) assert.equal(bytes.toString('ascii', 1, 4), 'PNG', local);
            else assert(bytes.toString().trimStart().startsWith('<svg'), local);
            images.add(local);
        }
        targets.add(local);
        links++;
    }
    if (readers.includes(file)) {
        for (const key of ['LICENSE', 'scripts/dev.ps1', 'sourcemap/INDEX.md', 'docs/build.md']) {
            assert(targets.has(key), file + ' is missing ' + key);
        }
        assert([...targets].some(t => t.endsWith('.png')), 'No app screenshot in ' + file);
        assert([...targets].some(t => t.startsWith('docs/cover')), 'No cover in ' + file);
    }
}
console.log('Verified', pages.length, 'documents,', links, 'local links,', images.size, 'images and the GPLv3 text.');
