// No browser, system font, or network required. CI checks the exact face that ships.
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { unpackFont } from '../lib/font-pack.mjs';
import { verifyFont } from '../lib/embedded.mjs';

// Read the full Unicode cmap of the pinned regular face, not OS fallback coverage.
function charmap(font) {
    const u32 = offset => font.readUInt32BE(offset);
    const u16 = offset => font.readUInt16BE(offset);
    const end = 12 + 16 * u16(4);
    for (let table = 12; table < end; table += 16) {
        if (font.toString('ascii', table, table + 4) !== 'cmap') continue;
        const off = u32(table + 8);
        for (let entry = off + 4; entry < off + 4 + u16(off + 2) * 8; entry += 8) {
            const sub = off + u32(entry + 4);
            if (u16(sub) !== 12) continue;
            const glyphs = new Set();
            for (let j = 0; j < u32(sub + 12); j++) {
                const group = sub + 16 + j * 12;
                const first = u32(group);
                const last = u32(group + 4);
                for (let cp = first; cp <= last; cp++) {
                    if (u32(group + 8) + cp - first !== 0) glyphs.add(cp);
                }
            }
            return glyphs;
        }
    }
    throw new Error('Expected a full Unicode cmap in LXGW WenKai');
}

const path = file => new URL('../../' + file, import.meta.url);
const font = unpackFont(readFileSync(path('assets/LXGWWenKai-Regular.packed.br')));
verifyFont(font);
const glyphs = charmap(font);
for (const [lo, hi] of [[0x20, 0x7e], [0x3041, 0x3096], [0x30a1, 0x30fa], [0x4e00, 0x9fff], [0xff61, 0xff9f]]) {
    for (let cp = lo; cp <= hi; cp++) assert(glyphs.has(cp), 'Missing U+' + cp.toString(16));
}
const lines = file => readFileSync(path('locales/' + file), 'utf8').trimEnd().split(/\r?\n/);
const languages = lines('languages.tsv').slice(1).map(row => row.split('\t'));
const tags = languages.map(([, tag]) => tag);
const characters = languages.map(([, , name]) => new Set(name));
const catalog = new Set();
const launchKeys = new Set();
for (const file of readdirSync(path('locales')).filter(k => k.endsWith('.tsv') && k !== 'languages.tsv')) {
    const [header, ...rows] = lines(file);
    assert.equal(header, tags.join('\t'), file);
    for (const row of rows) {
        const fields = row.split('\t');
        const key = fields[0];
        assert(!catalog.has(key), 'Duplicate translation: ' + key);
        assert.equal(fields.length, tags.length, key);
        catalog.add(key);
        if (file === 'launcher.tsv') launchKeys.add(key);
        fields.forEach((text, index) => {
            assert(text.trim(), key);
            for (const c of text) characters[index].add(c);
        });
    }
}

// UI source uses quoted Chinese keys. Exclude fixtures and test modules.
// Also catch label tables (menus, presets, shortcuts) passed via variables.
const used = new Set();
const missing = [];
for (const file of readdirSync(path('src'), { recursive: true })) {
    if (!file.endsWith('.rs') || /\b(?:tests|qa|metrics|build)\b/.test(file)) continue;
    const src = readFileSync(path('src/' + file.replaceAll('\\', '/')), 'utf8')
        .split(/#\[cfg\([^\n]*\btest\b[^\n]*\)\]\s*mod tests\s*\{/)[0];
    const keys = /(?:bootstrap|mac_entry)\.rs$/.test(file) ? launchKeys : catalog;
    for (const match of src.matchAll(/"((?:[^"\\\n\r]|\\.)*)"/g)) {
        const key = match[1];
        if (keys.has(key)) used.add(key);
        else if (/\p{Script=Han}/u.test(key)) missing.push(file + ' ' + key);
    }
}
assert.deepEqual(missing, [], 'Untranslated labels in Rust source');
assert.deepEqual([...catalog].filter(key => !used.has(key)), [], 'Unused keys');
console.log(catalog.size, 'UI strings including', launchKeys.size, 'launcher strings,', glyphs.size, 'font code points');
for (const [i, tag] of tags.entries()) {
    const absent = [...characters[i]].filter(c => !glyphs.has(c.codePointAt(0)));
    assert.deepEqual(absent, [], tag + ' missing LXGW WenKai glyphs: ' + absent.join(''));
    console.log(tag, characters[i].size, 'distinct UI characters covered');
}
