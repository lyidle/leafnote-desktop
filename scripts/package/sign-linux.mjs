// Sign only named artifacts for this product. Verification never opens the private keyring.
import { createHash } from 'node:crypto'
import { createReadStream } from 'node:fs'
import { lstat, mkdtemp, readFile, rename, rm, writeFile } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { fingerprint, keyring, signer, verify } from '../signing/gpg.mjs'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const [action = 'verify', arch = 'amd64', dir = join(root,'dist')] = process.argv.slice(2)
if (!['sign','verify'].includes(action) || !['amd64','arm64'].includes(arch)) {
    throw new Error('Usage: node scripts/package/sign-linux.mjs sign|verify amd64|arm64 [dist]')
}
const dest = resolve(dir)
const prefix = 'LeafNote-Linux-' + arch
const names = [prefix + '.deb', prefix + '-Portable.tar.xz']
const manifest = prefix + '-SHA256SUMS.txt'
const regular = async p => {
    if (!(await lstat(p)).isFile()) throw new Error('Expected a regular file: ' + p)
    return p
}
if (!(await lstat(dest)).isDirectory()) throw new Error('Check the output directory')
if (names.some(n => n.startsWith('plugins/')) && !(await lstat(join(dest,'plugins'))).isDirectory()) {
    throw new Error('Check the plugin directory')
}

const sums = []
for (const name of names) {
    const file = await regular(join(dest, name))
    const hash = createHash('sha256')
    for await (const bytes of createReadStream(file)) hash.update(bytes)
    sums.push(hash.digest('hex') + '  ' + name)
}
const expected = sums.join('\n') + '\n'
const stage = await mkdtemp(join(dest, '.sign-'))
const ring = join(stage,'release.gpg')
let signing
try {
    await writeFile(ring,keyring(),{flag:'wx'})
    if (action === 'sign') {
        signing = signer()
        await writeFile(join(stage,manifest),expected,{flag:'wx'})
        const ready = []
        for (const [index, name] of [...names,manifest].entries()) {
            const source = name === manifest ? join(stage,name) : join(dest,name)
            const signature = join(stage, index + '.asc')
            await writeFile(signature,signing.sign(source),{flag:'wx'})
            verify(source,signature,ring)
            ready.push([signature, join(dest,name + '.asc')])
        }
        for (const [from, to] of ready) await rename(from,to)
        await rename(join(stage,manifest), join(dest,manifest))
    }
    if ((await readFile(await regular(join(dest,manifest)), 'utf8')) !== expected) throw new Error('Checksum mismatch')
    for (const name of [...names,manifest]) {
        const source = await regular(join(dest,name))
        verify(source,await regular(source + '.asc'),ring)
        console.log('Verified', name, fingerprint)
    }
} finally {
    signing?.close()
    if (dirname(stage) === dest) await rm(stage,{recursive:true,force:true})
}
