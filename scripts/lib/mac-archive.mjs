// Cross-build support for the Windows host. No disk image or OS tools are shipped.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { basename, dirname, join } from 'node:path';
import { inflateRawSync } from 'node:zlib';
import { verifyAdHoc } from './mac-signature.mjs';

function icnsPart(kind, data) {
    const head = Buffer.alloc(8);
    head.write(kind, 'ascii');
    head.writeUInt32BE(data.length + 8, 4);
    return Buffer.concat([head, data]);
}

export function macIcon(iconset) {
    const types = ['icp4', 'ic11', 'icp5', 'ic12', 'ic07', 'ic13', 'ic08', 'ic14', 'ic09', 'ic10'];
    const images = types.map((type, i) => {
        const size = [16, 32, 128, 256, 512][Math.floor(i / 2)];
        const name = 'icon_' + size + 'x' + size + (i % 2 ? '@2x' : '') + '.png';
        const png = readFileSync(join(iconset, name));
        assert.equal(png.toString('ascii', 1, 4), 'PNG');
        assert.equal(png.readUInt32BE(16), size * (1 + i % 2));
        assert.equal(png.readUInt32BE(20), png.readUInt32BE(16));
        return icnsPart(type, png);
    });
    return icnsPart('icns', Buffer.concat(images));
}

// Check every load command. A dependency on a build-machine path makes a
// seemingly successful cross build unusable once it leaves the machine.
export function checkMachO(path, arch, cross = false) {
    const file = readFileSync(path);
    assert.equal(file.readUInt32LE(0), 0xfeedfacf, 'Expected a 64-bit Mach-O executable');
    assert.equal(file.readUInt32LE(4), arch === 'arm64' ? 0x100000c : 0x1000007);
    assert.equal(file.readUInt32LE(12), 2);
    const dylibs = [];
    let signed = false, minVersion, cdhash;
    let offset = 32;
    for (let i = 0; i < file.readUInt32LE(16); i++) {
        const cmd = file.readUInt32LE(offset) & 0x7fffffff;
        const length = file.readUInt32LE(offset + 4);
        assert(length >= 8 && offset + length <= file.length, 'Bad load command');
        if ([0xc, 0x18, 0x1f].includes(cmd)) {
            const start = offset + file.readUInt32LE(offset + 8);
            const name = file.toString('utf8', start, file.indexOf(0, start));
            assert(name.startsWith('/usr/lib/') || name.startsWith('/System/Library/'), name);
            dylibs.push(name);
        } else if (cmd === 0x1d) {
            const start = file.readUInt32LE(offset + 8);
            const size = file.readUInt32LE(offset + 12);
            signed = size > 0 && start + size <= file.length && file.readUInt32BE(start) === 0xfade0cc0;
            if (cross) cdhash = verifyAdHoc(path, file, start, size);
        } else if (cmd === 0x32) {
            assert.equal(file.readUInt32LE(offset + 8), 1, 'Expected macOS');
            minVersion = file.readUInt32LE(offset + 12);
        }
        offset += length;
    }
    assert.equal(offset, 32 + file.readUInt32LE(20));
    assert.equal(minVersion, 12 << 16, 'Unexpected macOS deployment target');
    assert(signed, 'Missing code signature');
    for (const lib of dylibs) {
        assert(!/WebKit|WebView|WebCore|Chromium|Electron|JavaScriptCore/i.test(lib), lib);
    }
    assert(dylibs.some(x => x.includes('AppKit.framework')), 'Missing AppKit');
    return { dylibs, cdhash };
}

// ZIPs may omit parent directory entries, but must not add unrelated ones.
export function verifyEntries(entries, expectedFiles) {
    const files = new Set(expectedFiles);
    const dirs = new Set();
    for (const file of files) {
        for (let i = file.indexOf('/'); i !== -1; i = file.indexOf('/', i + 1)) {
            dirs.add(file.slice(0, i + 1));
        }
    }
    for (const name of entries) {
        assert((name.endsWith('/') ? dirs : files).delete(name), 'Unexpected or duplicate entry: ' + name);
    }
    assert.equal(files.size, 0, 'Missing files: ' + [...files]);
}

// Windows bsdtar writes ZIPs with DOS file attributes. Mark POSIX permissions
// in the central directory, so Finder can launch both setup and portable apps.
// The stage contains only a new bundle and, for portable builds, the marker.
export function windowsZip(folder, output, expectedFiles) {
    execFileSync('tar.exe', ['-a', '-cf', output, '--options', 'zip:compression-level=9', '-C', dirname(folder), basename(folder)], { windowsHide: true });
    const zip = readFileSync(output);
    const end = zip.length - 22;
    assert.equal(zip.readUInt32LE(end), 0x06054b50);
    let p = zip.readUInt32LE(end + 16);
    const entries = [];
    const count = zip.readUInt16LE(end + 10);
    for (let i = 0; i < count; i++) {
        assert.equal(zip.readUInt32LE(p), 0x02014b50);
        const n = zip.readUInt16LE(p + 28);
        const name = zip.toString('utf8', p + 46, p + 46 + n);
        entries.push(name);
        const dir = name.endsWith('/');
        const executable = name.includes('/Contents/MacOS/');
        zip[p + 5] = 3;
        const mode = dir ? 0o40755 : executable ? 0o100755 : 0o100644;
        zip.writeUInt32LE(mode * 65536 + (dir ? 16 : 0), p + 38);
        if (!dir) {
            assert(expectedFiles.includes(name), 'Unexpected ZIP file: ' + name);
            const local = zip.readUInt32LE(p + 42);
            assert.equal(zip.readUInt32LE(local), 0x04034b50);
            const start = local + 30 + zip.readUInt16LE(local + 26) + zip.readUInt16LE(local + 28);
            const data = zip.subarray(start, start + zip.readUInt32LE(p + 20));
            const bytes = zip.readUInt16LE(p + 10) === 8 ? inflateRawSync(data) : data;
            assert(bytes.equals(readFileSync(join(dirname(folder), name))), 'ZIP mismatch: ' + name);
        }
        p += 46 + n + zip.readUInt16LE(p + 30) + zip.readUInt16LE(p + 32);
    }
    assert.equal(p, end);
    verifyEntries(entries, expectedFiles);
    writeFileSync(output, zip);
}
