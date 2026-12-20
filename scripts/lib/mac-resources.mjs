// One catalog drives Info.plist, the signed resources and both ZIP verifiers.
import assert from 'node:assert/strict';
import { catalog, tags } from './catalog.mjs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const codes = tags.map(tag => tag === 'zh-CN' ? 'zh-Hans' : tag);
assert.equal(new Set(codes.map(code => code.toLowerCase())).size, codes.length, 'Duplicate .lproj directory');
export const localizationKeys = '<key>CFBundleDevelopmentRegion</key><string>' + codes[0] + '</string>\n'
    + '<key>CFBundleLocalizations</key><array>' + codes.map(code => '<string>' + code + '</string>').join('') + '</array>';

const launcher = catalog('launcher.tsv');
const browser = catalog('browser.tsv');
const appNames = launcher('墨页');
const uninstallNames = catalog('installer.tsv')('墨页卸载向导');
export const bundles = {
    app: { id: 'dev.leafnote.desktop', executable: 'LeafNote' },
    setup: { id: 'dev.leafnote.setup', executable: 'LeafNote' },
    uninstall: { id: 'dev.leafnote.uninstall', executable: 'Uninstall' },
};
const types = browser('Markdown · 纯文本').map(value => {
    const names = value.split(' · ');
    assert(names.length === 2 && names.every(name => name.trim()), 'Expected two document names: ' + value);
    return names;
});

// The nonlocalized CFBundleTypeName values are also the .strings lookup keys.
export const markdownType = 'Markdown';
export const plainTextType = 'Plain Text';
const paths = codes.map(code => 'Resources/' + code + '.lproj/InfoPlist.strings');

export function localizedInfo(role) {
    return paths.map((path, i) => {
        const name = (role === 'uninstall' ? uninstallNames : appNames)[i];
        const strings = { CFBundleName: name, CFBundleDisplayName: name };
        if (role === 'app') [strings[markdownType], strings[plainTextType]] = types[i];
        const text = Object.entries(strings).map(([key, value]) =>
            JSON.stringify(key) + ' = ' + JSON.stringify(value) + ';\n').join('');
        return [path, text];
    });
}

export function bundleResources(role) {
    return ['Resources/LeafNote.icns', ...paths, ...(role === 'setup' ? ['Resources/LeafNote.zip', 'Resources/Uninstall.zip'] : [])];
}

export function bundleFiles(role) {
    return ['Info.plist', 'MacOS/' + bundles[role].executable, ...bundleResources(role), '_CodeSignature/CodeResources'];
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
    assert.equal(process.argv[2], '--files');
    console.log(JSON.stringify(Object.fromEntries(Object.keys(bundles).map(role => [role, bundleFiles(role)]))));
}
