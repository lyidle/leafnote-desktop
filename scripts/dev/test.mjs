import assert from 'node:assert/strict'
import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { spawnSync } from 'node:child_process'
import { items, title } from './actions.mjs'
import { keys, render } from './menu.mjs'
import { launchWindowsDev, root } from './run.mjs'

// Only reviewed source files are packaged. A new screen must travel with its imports.
const ark = 'harmony/entry/src/main/ets/'
const list = readFileSync(join(root, 'scripts/lib/harmony-source.ps1'), 'utf8')
const packaged = Array.from(list.matchAll(/'(harmony\/entry\/src\/main\/ets\/[^']+\.ets)'/g), m => m[1])
const screens = readdirSync(join(root, ark), { recursive: true })
    .filter(name => name.endsWith('.ets')).map(name => ark + name.replaceAll('\\', '/'))
assert.deepEqual(packaged.sort(), screens.sort(), 'Check the ArkTS allowlist in scripts/lib/harmony-source.ps1')

const cli = (...args) => spawnSync(process.execPath, ['scripts/dev.mjs', ...args], {
    cwd: root, encoding: 'utf8', timeout: 15000, windowsHide: true
})
assert.equal(new Set(items.map(i => i.id)).size, items.length)
assert(items.length <= keys.length)
const selected = render(title, items, 0, 80)
assert.equal(selected.filter(x => x.includes('›')).length, 1)
assert.match(selected.join(' '), /\x1b\[1;36m/)
assert(!render(title, items, 1, 42, false, 3).join(' ').includes('\x1b['))
const listed = cli('--list')
assert.equal(listed.status, 0)
assert.equal(cli().stdout, listed.stdout)
for (const item of items) {
    assert.match(item.id, /^[a-z]+(?:-[a-z]+)*$/)
    assert.equal(typeof item.execute, 'function')
    assert(listed.stdout.includes(item.id))
    const output = cli(item.id, '--plan')
    assert.equal(output.status, 0, output.stderr)
    assert(output.stdout.includes(item.title) && output.stdout.includes(item.steps[0]))
}
if (process.platform === 'win32') {
    assert.equal(items[0].id, 'dev')
    // Exercise the very same shell and -Build arguments as item 1 without opening a window.
    const plan = launchWindowsDev(['-WhatIf'], { ...process.env, PATH: process.env.SystemRoot + '\\System32' }, 'pipe')
    assert.match(plan, /cargo build --locked --bin leafnote /)
    assert.match(cli('windows-qa', '--plan').stdout, /独立 Windows 桌面/)
    const probe = spawnSync('pwsh', ['-NoProfile', '-NonInteractive', '-File', 'scripts/dev/desktop.ps1', '-Probe'], {
        cwd: root, encoding: 'utf8', windowsHide: true, timeout: 30000,
        env: { ...process.env, NATIVE_QA_DESKTOP: 'NativeQA_' + '0'.repeat(32) }
    })
    assert.equal(probe.status, 1, probe.stderr)
    assert.match(probe.stderr, /QA desktop unavailable/)
}
assert.equal(cli('unknown-action').status, 1)
assert.equal(cli('check', 'check').status, 1)

console.log('Verified', items.length, 'actions · dry run, terminal, invalid arguments and noninteractive default')
