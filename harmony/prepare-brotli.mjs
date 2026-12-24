// Fetch only during builds. A local copy can be supplied for air-gapped SDKs.
import { createHash } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('.', import.meta.url))
const folder = resolve(root, '.native-deps', 'brotli')
const version = '1.2.0'
const sha = '816c96e8e8f193b40151dad7e8ff37b1221d019dbcb9c35cd3fadbfe6477dfec'
const archive = process.env.BROTLI_ARCHIVE || resolve(folder, 'brotli-' + version + '.tar.gz')
mkdirSync(folder, { recursive: true })
const digest = bytes => createHash('sha256').update(bytes).digest('hex')
if (!process.env.BROTLI_ARCHIVE && (!existsSync(archive) || digest(readFileSync(archive)) !== sha)) {
    const source = execFileSync('curl', ['--proto', '=https', '-fsSL', '--retry', '2', '--max-time', '180',
        'https://codeload.github.com/google/brotli/tar.gz/refs/tags/v' + version],
    { maxBuffer: 4 * 1024 * 1024, windowsHide: true })
    if (digest(source) !== sha) throw new Error('Unexpected Brotli source archive')
    writeFileSync(archive, source)
}
if (digest(readFileSync(archive)) !== sha) throw new Error('Invalid BROTLI_ARCHIVE for v' + version)
execFileSync('tar', ['-xzf', archive, '-C', folder, '--strip-components=1',
    ...['c/include', 'c/common', 'c/dec', 'LICENSE'].map(file => 'brotli-' + version + '/' + file)],
{ windowsHide: true })
copyFileSync(resolve(folder, 'LICENSE'), resolve(root, 'entry/src/main/resources/rawfile/Brotli-LICENSE.txt'))
