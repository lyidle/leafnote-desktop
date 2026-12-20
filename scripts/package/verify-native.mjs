// Compare the normal target-specific dependency graphs. Cargo.lock also
// contains optional packages and tools for platforms we do not ship.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { verifyTypes } from '../lib/mac-types.mjs';
import { checkMachO } from '../lib/mac-archive.mjs';
import { checkWindowsBinary, checkSetupPayload } from '../lib/windows-verify.mjs';
import { assertPortableSources } from '../lib/release-flags.mjs';
import { checkEmbeddedAssets } from '../lib/embedded.mjs';

const cwd = fileURLToPath(new URL('../../', import.meta.url));
const args = process.argv.slice(2);
if (args[0] === '--windows') {
    assert.equal(args.length, 4, 'Specify Windows architecture, app and setup executables');
    for (const [i, bin] of args.slice(2).entries()) {
        assertPortableSources(bin);
        if (i === 0) checkEmbeddedAssets(bin, { target: 'windows-' + args[1] });
        console.log(bin, checkWindowsBinary(bin, args[1], i === 1).join(' '));
    }
    checkSetupPayload(args[3], args[2]);
    console.log('Windows', args[1], 'verified setup payload matches standalone binary');
} else if (args[0] === '--macos') {
    assert.equal(args.length, 5, 'Specify architecture, editor, setup and uninstaller');
    assert(['arm64', 'x86_64'].includes(args[1]));
    for (const [bin, role] of [[args[3], 'setup'], [args[4], 'uninstall']]) {
        verifyTypes(bin, role);
        assertPortableSources(bin);
        checkMachO(bin, args[1], true);
    }
    verifyTypes(args[2], 'app');
    assertPortableSources(args[2]);
    checkEmbeddedAssets(args[2], { target: 'macos-' + args[1], metalSource: true });
    const { dylibs, cdhash } = checkMachO(args[2], args[1], true);
    assert(dylibs.some(lib => lib.includes('/Metal.framework/')), 'Missing Metal');
    console.log('macOS', args[1], 'signature and', dylibs.length, 'native imports checked, cdhash', cdhash);
} else {
    for (const target of ['x86_64-pc-windows-msvc', 'aarch64-pc-windows-msvc', 'i686-pc-windows-msvc', 'aarch64-apple-darwin', 'x86_64-apple-darwin']) {
        const stdout = execFileSync('cargo', [
            'tree', '--locked', '--offline', '--target', target, '--features', 'packed-setup',
            '--edges', 'normal', '--prefix', 'none', '--format', '{p}',
        ], { encoding: 'utf8', cwd, windowsHide: true });
        const names = new Set(stdout.trim().split(/\r?\n/).map(line => line.split(' ')[0]));
        for (const lib of ['gpui', 'gpui-kit', 'gpui-component']) assert(names.has(lib), lib);
        for (const lib of names) {
            assert(!/webview|webkit|electron|libcef|chromium|^(?:cef|wry|tauri)(?:-|$)/i.test(lib), lib);
        }
        console.log(target, 'native GPUI graph checked, unique package names', names.size);
    }
}
