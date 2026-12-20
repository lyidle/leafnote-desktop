// Keep file!() strings and generated Rust code locations useful without
// embedding the build machine's project and Cargo home in release binaries.
import assert from 'node:assert/strict';
import { readFileSync, realpathSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const sep = '\x1f';
const prefixes = new Map();
function map(path, alias) {
    const paths = new Set([path]);
    try { paths.add(realpathSync.native(path)); } catch { /* First run */ }
    for (const p of paths) {
        assert(!/[\r\n\x1f]/.test(p), 'Unsupported path separator in build directory');
        prefixes.set(p, alias);
        if (process.platform === 'win32') prefixes.set(p.replaceAll('\\', '/'), alias);
    }
}
map(resolve(process.env.CARGO_HOME || join(homedir(), '.cargo')), 'cargo');
map(resolve(dirname(fileURLToPath(import.meta.url)), '../..'), 'leafnote');

export function assertPortableSources(file) {
    const bytes = readFileSync(file);
    for (const prefix of prefixes.keys()) {
        assert(!bytes.includes(prefix) && !bytes.includes(Buffer.from(prefix, 'utf16le')),
            'Unexpected local source path in ' + file);
    }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
    const target = process.argv[2];
    assert(['windows', 'macos'].includes(target), 'Specify windows or macos');
    const flags = target === 'windows' ? ['-C', 'target-feature=+crt-static'] : [];
    for (const [prefix, alias] of prefixes) flags.push('--remap-path-prefix=' + prefix + '=' + alias);
    process.stdout.write(flags.join(sep));
}
