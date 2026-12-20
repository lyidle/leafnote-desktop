// Synthetic metadata and seals only. No real app, signer or release tree.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { lstatSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { verifyEntries } from '../lib/mac-archive.mjs';
import { bundles, bundleFiles, bundleResources, localizedInfo } from '../lib/mac-resources.mjs';
import { verifyResources } from '../lib/mac-signature.mjs';
import { bundlePlist, verifyTypes } from '../lib/mac-types.mjs';

const target = fileURLToPath(new URL('../../target', import.meta.url));
function fixture(t, role) {
    mkdirSync(target, { recursive: true });
    assert(lstatSync(target).isDirectory());
    const dir = mkdtempSync(join(target, 'mac-uninstall-test-'));
    t.after(() => {
        assert.equal(dirname(dir), target);
        assert(lstatSync(dir).isDirectory());
        rmSync(dir, { recursive: true });
    });
    const contents = join(dir, 'Contents');
    const strings = new Map(localizedInfo(role));
    for (const path of bundleFiles(role)) {
        const file = join(contents, path);
        mkdirSync(dirname(file), { recursive: true });
        writeFileSync(file, path === 'Info.plist' ? bundlePlist(role) : strings.get(path) ?? path);
    }
    const entries = bundleResources(role).map(name => {
        const hash = createHash('sha256').update(readFileSync(join(contents, name))).digest('base64');
        return '<key>' + name + '</key><dict><key>hash2</key><data>' + hash + '</data></dict>';
    });
    writeFileSync(join(contents, '_CodeSignature/CodeResources'), '<key>files2</key><dict>' + entries.join('') + '</dict>');
    return { contents, exe: join(contents, 'MacOS', bundles[role].executable) };
}

test('only setup contains the two sealed ZIPs', t => {
    const { contents, exe } = fixture(t, 'setup');
    verifyTypes(exe, 'setup');
    verifyResources(contents, 'setup');
    assert.deepEqual(bundleResources('setup').filter(f => f.endsWith('.zip')), ['Resources/LeafNote.zip', 'Resources/Uninstall.zip']);
    for (const role of ['app', 'uninstall']) {
        assert(!bundleFiles(role).some(f => f.endsWith('.zip')));
    }
    writeFileSync(join(contents, 'Resources/Uninstall.zip'), 'changed');
    assert.throws(() => verifyResources(contents, 'setup'), /hash mismatch.*Uninstall.zip/);
});

test('uninstaller is a separate localized, document-free Finder application', t => {
    const { contents, exe } = fixture(t, 'uninstall');
    verifyTypes(exe, 'uninstall');
    verifyResources(contents, 'uninstall');
    const plist = bundlePlist('uninstall');
    assert(plist.includes('<key>CFBundleExecutable</key><string>Uninstall</string>'));
    assert(plist.includes('<key>CFBundleIdentifier</key><string>dev.leafnote.uninstall</string>'));
    assert(plist.includes('<key>CFBundlePackageType</key><string>APPL</string>'));
    assert(!plist.includes('CFBundleDocumentTypes'));
    assert(localizedInfo('uninstall').every(([, value]) => !value.includes('"Markdown"')));
    assert(bundlePlist('app').includes('CFBundleDocumentTypes'));
    assert.throws(() => verifyTypes(exe, 'app'), /executable name/);
    writeFileSync(join(contents, 'Info.plist'), bundlePlist('setup'));
    assert.throws(() => verifyTypes(exe, 'uninstall'), /bundle metadata/);
});

test('portable and nested ZIP manifests reject extra, duplicate and missing files', () => {
    const paths = (name, role) => bundleFiles(role).map(file => name + '.app/Contents/' + file);
    const portable = [...paths('LeafNote/LeafNote', 'app'), 'LeafNote/data/portable.flag'];
    const helper = paths('Uninstall', 'uninstall');
    verifyEntries(helper, helper);
    assert.throws(() => verifyEntries([...portable, ...helper], portable));
    assert.throws(() => verifyEntries([...helper, helper[0]], helper));
    assert.throws(() => verifyEntries(helper.filter(f => !f.endsWith('/MacOS/Uninstall')), helper));
});
