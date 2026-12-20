// Share the app's language order and escape rules across binary verifiers.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

function table(file) {
    const text = readFileSync(new URL('../../locales/' + file, import.meta.url), 'utf8');
    return text.replace(/\r?\n$/, '').split(/\r?\n/).map(line => line.split('\t'));
}

const [header, ...languages] = table('languages.tsv');
assert.deepEqual(header, ['variant', 'tag', 'name']);
export const tags = languages.map(row => {
    assert.equal(row.length, 3, 'Invalid languages.tsv row');
    assert.match(row[1], /^[a-zA-Z]{2,8}(?:-[a-zA-Z0-9]{1,8})*$/, 'Invalid language tag');
    return row[1];
});
assert(tags.length, 'Missing bundle languages');

export function catalog(file) {
    const [columns, ...rows] = table(file);
    assert.deepEqual(columns, tags, file + ' language order');
    const translations = new Map(rows.map(row => [row[0], row]));
    assert.equal(translations.size, rows.length, 'Duplicate key in ' + file);
    return key => {
        const values = translations.get(key);
        assert.equal(values?.length, tags.length, 'Missing translation for ' + key);
        return values.map(value => {
            assert(value.trim(), 'Missing translation for ' + key);
            // Match src/i18n/build.rs before quoting the value for .strings.
            return value.replace(/\\(.|$)/g, (_, escape) => {
                const decoded = { n: '\n', r: '\r', t: '\t', '\\': '\\' }[escape];
                assert(decoded, 'Invalid escape in ' + key);
                return decoded;
            });
        });
    };
}
