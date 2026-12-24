import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
const path = file => new URL('../../' + file, import.meta.url);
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
console.log(catalog.size, 'UI strings including', launchKeys.size,'launcher strings');
for (const [i, tag] of tags.entries()) console.log(tag, characters[i].size, 'distinct UI characters');
