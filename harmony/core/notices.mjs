// Keep ArkUI notices independent of the larger GPUI dependency graph.
import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = dirname(fileURLToPath(import.meta.url))
const notices = join(root, 'THIRD-PARTY.txt')
const args = ['metadata', '--offline', '--locked', '--format-version', '1', '--filter-platform', 'aarch64-unknown-linux-ohos']
const { packages } = JSON.parse(execFileSync('cargo', args, { cwd: root, encoding: 'utf8', windowsHide: true }))
const texts = new Map()
for (const dep of packages.filter(p => p.source).sort((a, b) => a.id < b.id ? -1 : 1)) {
  const files = ['LICENSE-MIT']
  if (dep.license === '(MIT OR Apache-2.0) AND Unicode-3.0') {
    files.push('LICENSE-UNICODE')
  } else {
    assert(['MIT', 'MIT OR Apache-2.0', 'Apache-2.0 OR MIT', 'Unlicense OR MIT'].includes(dep.license),
      'Review the license of ' + dep.name)
  }
  for (const file of files) {
    const license = readFileSync(join(dirname(dep.manifest_path), file), 'utf8')
      .replace(/\r\n/g, '\n').replace(/[ \t]+$/gm, '').trim()
    const list = texts.get(license) ?? []
    list.push(dep.name + ' ' + dep.version + ' / ' + file)
    texts.set(license, list)
  }
}
const content = [...texts].map(([text, list]) => list.join('\n') + '\n\n' + text).join('\n\n') + '\n'
if (process.argv.includes('--check')) {
  assert.equal(readFileSync(notices, 'utf8').replace(/\r\n/g, '\n'), content, 'Refresh ArkUI notices')
} else {
  writeFileSync(notices, content)
}
console.log('ArkUI license texts', texts.size)
