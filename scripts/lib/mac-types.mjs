import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { basename, dirname, join } from 'node:path';
import { verifyEntries } from './mac-archive.mjs';
import { bundles, bundleFiles, localizationKeys, localizedInfo, markdownType, plainTextType } from './mac-resources.mjs';

// Derive the suffixes from the same list as the indexer and settings UI.
const rust = readFileSync(new URL('../../src/storage/index.rs', import.meta.url), 'utf8');
const suffixes = JSON.parse(rust.match(/pub const EXTENSIONS:[^=]+?= &([^;]+);/)[1]);
assert(suffixes.includes('txt') && suffixes.includes('md'));
assert(suffixes.every(ext => /^[a-z]+$/.test(ext)));
const markdown = suffixes.filter(ext => ext !== 'txt').map(ext => '<string>' + ext + '</string>').join('');
const documents = `<key>CFBundleDocumentTypes</key><array>
<dict>
<key>CFBundleTypeName</key><string>${markdownType}</string>
<key>CFBundleTypeRole</key><string>Editor</string>
<key>LSHandlerRank</key><string>Alternate</string>
<key>LSItemContentTypes</key><array><string>net.daringfireball.markdown</string></array>
</dict>
<dict>
<key>CFBundleTypeName</key><string>${plainTextType}</string>
<key>CFBundleTypeRole</key><string>Editor</string>
<key>LSHandlerRank</key><string>Alternate</string>
<key>LSItemContentTypes</key><array><string>public.plain-text</string></array>
</dict>
</array>
<key>UTImportedTypeDeclarations</key><array><dict>
<key>UTTypeIdentifier</key><string>net.daringfireball.markdown</string>
<key>UTTypeDescription</key><string>${markdownType}</string>
<key>UTTypeConformsTo</key><array><string>public.plain-text</string></array>
<key>UTTypeTagSpecification</key><dict>
<key>public.filename-extension</key><array>${markdown}</array>
<key>public.mime-type</key><string>text/markdown</string>
</dict></dict></array>`;

const version = readFileSync(new URL('../../Cargo.toml', import.meta.url), 'utf8').match(/^version = "(\d+\.\d+\.\d+)"/m)[1];
export function bundlePlist(role) {
    const { id, executable } = bundles[role];
    return `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>${id}</string>
<key>CFBundleExecutable</key><string>${executable}</string>
<key>CFBundleName</key><string>${executable}</string>
<key>CFBundleDisplayName</key><string>${executable}</string>
<key>CFBundleIconFile</key><string>LeafNote.icns</string>
<key>CFBundleVersion</key><string>${version}</string>
<key>CFBundleShortVersionString</key><string>${version}</string>
${localizationKeys}
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSHighResolutionCapable</key><true/>
<key>LSMinimumSystemVersion</key><string>12.0</string>
${role !== 'app' ? '<key>LSUIElement</key><true/>' : documents}
</dict></plist>
`;
}

function* entries(dir, prefix = '') {
    for (const item of readdirSync(dir, { withFileTypes: true })) {
        const name = prefix + item.name;
        if (item.isDirectory()) {
            yield name + '/';
            yield* entries(join(dir, item.name), name + '/');
        } else {
            assert(item.isFile(), 'Invalid bundle entry: ' + name);
            yield name;
        }
    }
}

export function verifyTypes(exe, role) {
    const contents = dirname(dirname(exe));
    assert.equal(basename(exe), bundles[role].executable, 'Invalid executable name');
    verifyEntries(entries(contents), bundleFiles(role));
    const info = readFileSync(join(contents, 'Info.plist'), 'utf8');
    assert.equal(info, bundlePlist(role), 'Unexpected ' + role + ' bundle metadata');
    for (const [file, text] of localizedInfo(role)) {
        assert.equal(readFileSync(join(contents, file), 'utf8'), text, 'Incorrect localization: ' + file);
    }
    if (role !== 'app') {
        assert(!/CFBundleDocumentTypes|UTImportedTypeDeclarations|LSItemContentTypes/.test(info), 'Launchers must not claim documents');
    }
}
