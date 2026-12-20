// Inspect import names from Windows PE files without relying on an installed
// Visual Studio shell. All offsets refer to files produced by our own build.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

import { brotliDecompressSync } from 'node:zlib';
import { createHash } from 'node:crypto';

import { catalog } from './catalog.mjs';

const names = catalog('launcher.tsv')('墨页');
const machines = { x64: 0x8664, x86: 0x014c, arm64: 0xaa64 };

// The Windows bundle places immutable byte streams after the last aligned PE
// section. Their bytes are present in the file, outside SizeOfImage.
export function mappedFileEnd(bytes) {
    assert.equal(bytes.readUInt16LE(0), 0x5a4d);
    const pe = bytes.readUInt32LE(0x3c);
    assert.equal(bytes.readUInt32LE(pe), 0x4550);
    const first = pe + 24 + bytes.readUInt16LE(pe + 20);
    let end = 0;
    for (let i = 0; i < bytes.readUInt16LE(pe + 6); i++) {
        const section = first + 40 * i;
        end = Math.max(end, bytes.readUInt32LE(section + 20) + bytes.readUInt32LE(section + 16));
    }
    assert(end > first && end <= bytes.length, 'Unexpected PE layout');
    return end;
}

export function checkSetupPayload(file, app) {
    const setup = readFileSync(file);
    const exe = readFileSync(app);
    const at = mappedFileEnd(setup);
    assert.equal(setup.toString('ascii', at, at + 12), 'LeafNoteBr02');
    const codeSize = mappedFileEnd(exe);
    const packedSize = setup.readUInt32LE(at + 12);
    const total = setup.readUInt32LE(at + 16);
    const fontSize = setup.readUInt32LE(at + 20);
    assert.equal(total, exe.length);
    assert.equal(codeSize + fontSize, total);
    assert.equal(setup.length, at + 56 + packedSize + fontSize, 'Unexpected package length');
    assert(createHash('sha256').update(exe).digest().equals(setup.subarray(at + 24, at + 56)), 'Setup digest mismatch');
    const compressed = setup.subarray(at + 56, at + 56 + packedSize);
    assert(brotliDecompressSync(compressed, { maxOutputLength: codeSize }).equals(exe.subarray(0, codeSize)), 'Different program');
    const font = exe.subarray(codeSize);
    assert.equal(font.toString('ascii', 0, 12), 'LeafNoteFont');
    assert(font.subarray(12).equals(readFileSync(new URL('../../assets/LXGWWenKai-Regular.packed.br', import.meta.url))));
    assert(setup.subarray(at + 56 + packedSize).equals(font), 'Different bundled font');
}

function imports(bytes, arch) {
    assert(Object.hasOwn(machines, arch), 'Unsupported machine');
    assert.equal(bytes.toString('ascii', 0, 2), 'MZ');
    const pe = bytes.readUInt32LE(0x3c);
    assert.equal(bytes.readUInt32LE(pe), 0x4550);
    assert.equal(bytes.readUInt16LE(pe + 4), machines[arch], 'Expected ' + arch);
    const flags = bytes.readUInt16LE(pe + 22);
    assert(flags & 0x20, 'Expected large address awareness');
    const opt = pe + 24;
    assert.equal(bytes.readUInt16LE(opt), arch === 'x86' ? 0x10b : 0x20b, 'Wrong PE width');
    assert.equal(bytes.readUInt16LE(opt + 68), 2, 'Expected graphical application');
    const protection = bytes.readUInt16LE(opt + 70);
    assert((protection & 0x140) === 0x140, 'Missing ASLR or DEP');
    const sections = opt + bytes.readUInt16LE(pe + 20);
    function fileOffset(rva) {
        for (let i = 0; i < bytes.readUInt16LE(pe + 6); i++) {
            const section = sections + 40 * i;
            const delta = rva - bytes.readUInt32LE(section + 12);
            if (delta >= 0 && delta < bytes.readUInt32LE(section + 16)) {
                return bytes.readUInt32LE(section + 20) + delta;
            }
        }
        throw new Error('RVA outside the image');
    }
    // The executable's RT_MANIFEST (type 24, id 1) is distinct from XML
    // included as mere data. Require an explicit token for every language.
    const dirs = opt + (arch === 'x86' ? 96 : 112);
    const resources = fileOffset(bytes.readUInt32LE(dirs + 2 * 8));
    function entries(at) {
        const count = bytes.readUInt16LE(at + 12) + bytes.readUInt16LE(at + 14);
        return Array.from({ length: count }, (_, n) => at + 16 + n * 8);
    }
    function subdir(at, id) {
        const item = entries(at).find(p => bytes.readUInt32LE(p) === id);
        assert(item, 'Missing PE resource ' + id);
        const child = bytes.readUInt32LE(item + 4);
        assert(child & 0x80000000, 'Expected resource subdirectory');
        return resources + (child & 0x7fffffff);
    }
    // RT_VERSION, id 1. Check the complete strings (including the terminator)
    // and each language's own StringFileInfo, even for the small bootstrap.
    const versions = entries(subdir(subdir(resources, 16), 1));
    assert.equal(versions.length, names.length, 'Missing application language resources');
    const remaining = [...names];
    for (const item of versions) {
        const lang = bytes.readUInt32LE(item).toString(16).padStart(4, '0');
        const data = resources + bytes.readUInt32LE(item + 4);
        const start = fileOffset(bytes.readUInt32LE(data));
        const size = bytes.readUInt32LE(data + 4);
        assert(size > 0 && start + size <= bytes.length, 'Truncated VERSIONINFO');
        const fields = bytes.toString('utf16le', start, start + size).split('\0');
        assert(fields.some(x => x.toLowerCase().endsWith(lang + '04b0')), 'Wrong StringFileInfo for ' + lang);
        const values = ['ProductName', 'FileDescription'].map(k => {
            const at = fields.findIndex(x => x.endsWith(k));
            assert(at >= 0, 'Missing version field ' + k);
            return fields.slice(at + 1).find(Boolean);
        });
        const at = remaining.indexOf(values[0]);
        assert(at >= 0 && values[0] === values[1], 'Incorrect application name for ' + lang);
        remaining.splice(at, 1);
    }
    const languages = entries(subdir(subdir(resources, 24), 1));
    assert(languages.length, 'Empty executable manifest');
    for (const item of languages) {
        const data = resources + bytes.readUInt32LE(item + 4);
        const start = fileOffset(bytes.readUInt32LE(data));
        const size = bytes.readUInt32LE(data + 4);
        assert(size && start + size <= bytes.length, 'Truncated executable manifest');
        const xml = bytes.toString('utf8', start, start + size);
        const levels = xml.match(/<requestedExecutionLevel\b[^>]*>/g) ?? [];
        assert.equal(levels.length, 1, 'Missing requested execution level');
        assert.match(levels[0], /\blevel\s*=\s*["']asInvoker["']/);
        assert.match(levels[0], /\buiAccess\s*=\s*["']false["']/);
    }
    const dlls = new Set();
    // IMAGE_DIRECTORY_ENTRY_IMPORT and IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT.
    for (const [kind, stride, name] of [[1, 20, 12], [13, 32, 4]]) {
        const item = dirs + 8 * kind;
        const address = bytes.readUInt32LE(item);
        if (!address) continue;
        const first = fileOffset(address);
        const end = first + bytes.readUInt32LE(item + 4);
        for (let p = first; p + stride <= end; p += stride) {
            const rva = bytes.readUInt32LE(p + name);
            if (!rva) break;
            const pos = fileOffset(rva);
            const stop = bytes.indexOf(0, pos);
            assert(stop > pos && stop - pos < 260);
            dlls.add(bytes.toString('ascii', pos, stop).toLowerCase());
        }
    }
    return [...dlls].sort();
}

export function checkWindowsBinary(file, arch, setup = false, standalone = true) {
    const libs = imports(readFileSync(file), arch);
    assert(libs.includes('kernel32.dll') && libs.includes('user32.dll'));
    if (!setup) {
        for (const module of ['d3d11.dll', 'dwrite.dll', 'dxgi.dll']) {
            assert(libs.includes(module), 'Missing native GPUI dependency ' + module);
        }
    }
    for (const dll of libs) {
        assert(!/webview|webkit|chromium|libcef|chrome_elf|electron|mshtml/.test(dll), dll);
        if (standalone) assert(!/^(vcruntime|msvcp|concrt)\d+/.test(dll), dll);
    }
    return libs;
}
