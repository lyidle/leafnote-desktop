// Native macOS and Windows cross-builds share the same bundle layout.
// Both archives are staged and checked before replacing release files.
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
    chmodSync, copyFileSync, existsSync, lstatSync, mkdirSync, mkdtempSync,
    readFileSync, renameSync, rmSync, writeFileSync,
} from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { checkMachO, macIcon, verifyEntries, windowsZip } from './mac-archive.mjs';
import { bundles, bundleFiles, localizedInfo } from './mac-resources.mjs';
import { verifyResources } from './mac-signature.mjs';
import { bundlePlist, verifyTypes } from './mac-types.mjs';
import { assertPortableSources } from './release-flags.mjs';
import { checkEmbeddedAssets } from './embedded.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const [bin, launcher, iconset, signer] = process.argv.slice(2);
const cross = process.platform === 'win32';
const arch = process.env.LEAFNOTE_MAC_ARCH;
assert(['arm64', 'x86_64'].includes(arch), 'Use the macOS packaging entry point');
assert(bin && launcher && iconset && (cross ? signer : process.platform === 'darwin'));
assert.equal(resolve(launcher), resolve(dirname(bin), 'leafnote-mac-setup'));
for (const input of [bin, launcher]) assert(lstatSync(input).isFile(), 'Invalid bundle input: ' + input);
const stage = mkdtempSync(join(root, 'target', 'mac-bundle-'));
const out = join(root, 'dist');
const portable = join(stage, 'LeafNote');
const app = join(portable, 'LeafNote.app');
const installer = join(stage, 'disk', 'LeafNote Setup.app');
const uninstaller = join(stage, 'Uninstall.app');
const prefix = 'LeafNote-macOS-' + arch;
const wizard = join(stage, prefix + (cross ? '-Setup.zip' : '-Setup.dmg'));
const archive = join(stage, prefix + '-Portable.zip');
const icons = macIcon(iconset);
const files = (prefix, role = 'app') => bundleFiles(role).map(f => prefix + '/Contents/' + f);

function run(command, ...args) {
    const r = spawnSync(command, args, { stdio: 'inherit', windowsHide: true });
    if (r.error) throw r.error;
    if (r.status !== 0) throw Error(command + ' failed (' + r.status + ')');
}

function bundle(path, role) {
    const dir = join(path, 'Contents');
    const binary = join(dir, 'MacOS', bundles[role].executable);
    mkdirSync(dirname(binary), { recursive: true });
    mkdirSync(join(dir, 'Resources'), { recursive: true });
    copyFileSync(role === 'app' ? bin : launcher, binary);
    if (!cross) chmodSync(binary, 0o755);
    writeFileSync(join(dir, 'Resources', 'LeafNote.icns'), icons, { mode: 0o644 });
    for (const [file, text] of localizedInfo(role)) {
        const output = join(dir, file);
        mkdirSync(dirname(output));
        writeFileSync(output, text, { mode: 0o644 });
        if (!cross) run('plutil', '-lint', output);
    }
    const plist = join(dir, 'Info.plist');
    writeFileSync(plist, bundlePlist(role), { mode: 0o644 });
    if (!cross) run('plutil', '-lint', plist);
}

function sign(path) {
    if (cross) {
        run(signer, 'sign', path);
    } else {
        const id = process.env.LEAFNOTE_SIGN_IDENTITY || '-';
        const options = id === '-' ? [] : ['--timestamp', '--options', 'runtime'];
        run('codesign', '--force', ...options, '--sign', id, path);
        run('codesign', '--verify', '--strict', '--deep', path);
    }
}

function verify(path, role) {
    const binary = join(path, 'Contents', 'MacOS', bundles[role].executable);
    assertPortableSources(binary);
    verifyTypes(binary, role);
    checkMachO(binary, arch, cross);
    if (!cross) {
        const contents = join(path, 'Contents');
        for (const file of bundleFiles(role)) {
            const stat = lstatSync(join(contents, file));
            const mode = stat.mode;
            assert(stat.isFile() && stat.nlink === 1 && !(mode & 0o7022) && (mode & 0o400), 'Invalid file: ' + file);
            assert(file.startsWith('MacOS/') ? (mode & 0o100) : !(mode & 0o111), 'Invalid mode: ' + file);
        }
        verifyResources(contents, role);
    }
}

function zip(folder, output, expected) {
    if (cross) return windowsZip(folder, output, expected);
    run('ditto', '-c', '-k', '--keepParent', '--norsrc', folder, output);
    run('unzip', '-tq', output);
    const listing = execFileSync('unzip', ['-Z1', output], { encoding: 'utf8' });
    verifyEntries(listing.replace(/\n$/, '').split('\n'), expected);
}

function build() {
    mkdirSync(out, { recursive: true });
    assert(!lstatSync(out).isSymbolicLink(), 'Refusing redirected output directory');
    bundle(app, 'app');
    sign(app);
    verify(app, 'app');
    checkEmbeddedAssets(join(app, 'Contents', 'MacOS', 'LeafNote'), { target: 'macos-' + arch, metalSource: cross });
    // Sign two independent copies of the original tiny launcher. Neither the
    // helper nor its ZIP is part of the editor or the portable directory.
    bundle(uninstaller, 'uninstall');
    sign(uninstaller);
    verify(uninstaller, 'uninstall');
    bundle(installer, 'setup');
    const resources = join(installer, 'Contents', 'Resources');
    zip(app, join(resources, 'LeafNote.zip'), files('LeafNote.app'));
    zip(uninstaller, join(resources, 'Uninstall.zip'), files('Uninstall.app', 'uninstall'));
    sign(installer);
    verify(installer, 'setup');
    mkdirSync(join(portable, 'data'));
    writeFileSync(join(portable, 'data', 'portable.flag'), '1');
    if (cross) {
        zip(installer, wizard, files('LeafNote Setup.app', 'setup'));
    } else {
        run('hdiutil', 'create', '-volname', 'LeafNote', '-srcfolder', dirname(installer), '-format', 'UDZO', wizard);
        run('hdiutil', 'verify', wizard);
    }
    zip(portable, archive, [...files('LeafNote/LeafNote.app'), 'LeafNote/data/portable.flag']);
    for (const source of [wizard, archive]) {
        const file = join(out, basename(source));
        if (existsSync(file)) assert(lstatSync(file).isFile(), 'Not a regular file: ' + file);
        renameSync(source, file);
        console.log(createHash('sha256').update(readFileSync(file)).digest('hex') + '  ' + file);
    }
}

try {
    build();
} finally {
    // The path is returned by mkdtemp, never supplied by the caller.
    if (dirname(stage) === join(root, 'target') && !lstatSync(stage).isSymbolicLink()) {
        rmSync(stage, { recursive: true });
    }
}
