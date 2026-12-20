// Verify the ad-hoc signature written by rcodesign. Its CMS verifier requires
// a certificate, which an ad-hoc signature does not have. Validate each signed
// page and the bundle metadata instead (XNU cs_blobs.h, CodeDirectory v20400).
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { bundles, bundleResources } from './mac-resources.mjs';

const hash = data => createHash('sha256').update(data).digest();

// Both signers can mark .lproj resources optional. Require every expected path
// and its own SHA-256 entry in the flat files2 resource dictionaries.
export function verifyResources(contents, role, resources = readFileSync(join(contents, '_CodeSignature/CodeResources'))) {
    const sections = resources.toString('utf8').split('<key>files2</key>');
    assert.equal(sections.length, 2, 'Missing or duplicate files2 resource seal');
    const files = sections[1].split(/<key>rules2?<\/key>/, 1)[0];
    for (const name of bundleResources(role)) {
        const parts = files.split('<key>' + name + '</key>');
        assert.equal(parts.length, 2, 'Missing or duplicate resource seal: ' + name);
        const entry = parts[1].split('</dict>', 1)[0];
        assert(/^\s*<dict>/.test(entry), 'Invalid resource seal: ' + name);
        const digest = entry.match(/<key>hash2<\/key>\s*<data>([^<]+)<\/data>/);
        assert(digest, 'Missing SHA-256 for ' + name);
        const actual = hash(readFileSync(join(contents, name))).toString('base64');
        assert.equal(digest[1].replace(/\s/g, ''), actual, 'Resource hash mismatch: ' + name);
    }
}

export function verifyAdHoc(path, file, offset, size) {
    const contents = dirname(dirname(path));
    const blob = file.subarray(offset, offset + size);
    assert.equal(blob.readUInt32BE(0), 0xfade0cc0);
    assert(blob.readUInt32BE(4) <= size);
    const slots = new Map();
    for (let i = 0; i < blob.readUInt32BE(8); i++) {
        const kind = blob.readUInt32BE(12 + i * 8);
        const start = blob.readUInt32BE(16 + i * 8);
        const end = start + blob.readUInt32BE(start + 4);
        assert(end <= blob.readUInt32BE(4));
        assert(!slots.has(kind));
        slots.set(kind, blob.subarray(start, end));
    }
    const cd = slots.get(0);
    assert.equal(cd.readUInt32BE(0), 0xfade0c02);
    assert(cd.readUInt32BE(12) & 2, 'An ad-hoc signature was expected');
    const first = cd.readUInt32BE(16);
    const id = cd.readUInt32BE(20);
    const count = cd.readUInt32BE(28);
    assert.equal(cd.readUInt32BE(32), offset);
    assert.equal(cd[36], 32);
    assert.equal(cd[37], 2, 'Expected SHA-256');
    const page = 2 ** cd[39];
    assert.equal(count, Math.ceil(offset / page));
    assert.equal(first + 32 * count, cd.length);
    function check(slot, bytes) {
        const p = first + 32 * slot;
        assert(hash(bytes).equals(cd.subarray(p, p + 32)), 'Signature mismatch at slot ' + slot);
    }
    for (let i = 0; i < count; i++) {
        check(i, file.subarray(i * page, Math.min((i + 1) * page, offset)));
    }
    const info = readFileSync(join(contents, 'Info.plist'));
    const identifier = info.toString().match(/<key>CFBundleIdentifier<\/key>\s*<string>([^<]+)<\/string>/)[1];
    assert.equal(cd.toString('utf8', id, cd.indexOf(0, id)), identifier);
    assert.equal(cd.readUInt32BE(24), 3);
    check(-1, info);
    check(-2, slots.get(2));
    const resources = readFileSync(join(contents, '_CodeSignature/CodeResources'));
    check(-3, resources);
    const role = Object.keys(bundles).find(key => bundles[key].id === identifier);
    assert(role, 'Unexpected signed bundle identifier: ' + identifier);
    verifyResources(contents, role, resources);
    return hash(cd).subarray(0, 20).toString('base64');
}
