import { spawnSync } from 'node:child_process'
import { dirname, resolve } from 'node:path'
import { existsSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const windows = process.platform === 'win32'
const here = dirname(fileURLToPath(import.meta.url))
const run = (bin, args, input) => {
    const result = spawnSync(bin, args, { input, windowsHide: true, stdio: ['pipe','pipe','pipe'] })
    if (result.error || result.status !== 0) {
        throw new Error('Failed to run ' + bin + ' (' + (result.error?.code ?? result.status) + ')')
    }
    return result.stdout
}

function program(name) {
    if (!windows) return name
    const git = run('where.exe',['git.exe']).toString().trim().split(/\r?\n/)[0]
    const file = resolve(dirname(git), '../usr/bin', name + '.exe')
    return existsSync(file) ? file : name + '.exe'
}

const gpg = program('gpg')
const gpgv = program('gpgv')
const msys = windows && gpg.replaceAll('\\', '/').toLowerCase().endsWith('/usr/bin/gpg.exe')
const pathArg = p => msys ? p.replaceAll('\\', '/').replace(/^([A-Za-z]):/, (_, d) => '/'+d.toLowerCase()) : p
export const fingerprint = readFileSync(resolve(here,'linux.fingerprint'),'ascii').trim()
if (!/^[0-9A-F]{40}$/.test(fingerprint)) throw new Error('Check the release key fingerprint')

export function keyring() {
    const pub = readFileSync(resolve(here,'linux.asc'))
    return run(gpg, ['--batch', '--no-options', '--dearmor'], pub)
}

export function verify(path, signature, ring) {
    const status = run(gpgv, ['--keyring', pathArg(ring), '--status-fd', '1', pathArg(signature), pathArg(path)]).toString()
    if (!status.includes('[GNUPG:] VALIDSIG ' + fingerprint + ' ')) throw new Error('Invalid Linux release signer')
}

export function signer() {
    const base = process.env.APP_SIGNING_HOME || resolve(here, '../../local/signing')
    const home = resolve(base, 'linux')
    if (!existsSync(home)) throw new Error('Missing Linux signing directory. See docs/build.md.')
    const options = ['--no-options', '--homedir', pathArg(home)]
    const file = resolve(home, 'password.dpapi')
    let pass
    if (windows && existsSync(file)) {
        // PowerShell writes the DPAPI result only to this process's private pipe.
        const script = [
            "$ErrorActionPreference='Stop'",
            "$b=[IO.File]::ReadAllBytes($env:APP_GPG_DPAPI)",
            "$s=[Security.Cryptography.ProtectedData]::Unprotect($b,$null,'CurrentUser')",
            "try { [Console]::OpenStandardOutput().Write($s) } finally { [Array]::Clear($s) }",
        ].join('; ')
        const result = spawnSync('pwsh.exe', ['-NoProfile','-NonInteractive','-Command',script],
            { env: { ...process.env, APP_GPG_DPAPI: file }, stdio: ['ignore','pipe','pipe'], windowsHide: true })
        if (result.status !== 0 || !result.stdout?.length) throw new Error('Cannot unlock the local GPG key')
        pass = Buffer.concat([result.stdout, Buffer.from('\n')])
        result.stdout.fill(0)
        options.push('--batch', '--pinentry-mode', 'loopback', '--passphrase-fd', '0')
    }
    return {
        sign(path) {
            return run(gpg, [...options, '--local-user', fingerprint, '--armor', '--detach-sign',
                '--output', '-', pathArg(path)], pass)
        },
        close() { pass?.fill(0) }
    }
}
