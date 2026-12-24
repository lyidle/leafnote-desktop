import { spawnSync } from 'node:child_process'
import { existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync } from 'node:fs'
import { isAbsolute, join } from 'node:path'
import { fileURLToPath } from 'node:url'

export const root = fileURLToPath(new URL('../../', import.meta.url))
export const win = process.platform === 'win32'
export const node = process.execPath

export function environment(names) {
    const env = { ...process.env }
    const config = join(root, 'local/dev.json')
    if (existsSync(config)) {
        const settings = JSON.parse(readFileSync(config, 'utf8').replace(/^\uFEFF/, ''))
        for (const [name, value] of Object.entries(settings)) {
            if (!names.includes(name) || typeof value !== 'string' || !value || /[\0\r\n]/.test(value))
                throw new Error('请检查 local/dev.json 中的 ' + name)
            if (name.endsWith('_HOME') && !isAbsolute(value)) throw new Error(name + ' 需要绝对路径')
            env[name] = value
        }
    }
    return env
}

// Daily builds only require Windows PowerShell 5.1. Resolve the system host
// directly so a shell opened from Explorer does not need pwsh on PATH.
export function launchWindowsDev(flags, env, stdio = 'inherit') {
    const host = join(process.env.SystemRoot, 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe')
    return run(host, ['-NoLogo', '-NoProfile', '-NonInteractive', '-File', join(root, 'scripts/dev.ps1'),
        '-Build', ...flags], { env, stdio })
}

export function run(command, args, options = {}) {
    const result = spawnSync(command, args, {
        cwd: root, stdio: 'inherit', shell: false, windowsHide: true, encoding: 'utf8', ...options
    })
    if (result.error?.code === 'ENOENT' && command === 'pwsh') {
        throw new Error('此命令需要 PowerShell 7.4 及以上版本。请安装后重新打开终端。启动 Windows 开发版可直接选 1。')
    }
    if (result.error) throw result.error
    if (result.status !== 0) throw new Error(command + ' 运行失败 · ' + (result.signal ?? result.status))
    return result.stdout
}

export function scratch() {
    let dir = root
    for (const part of ['target', 'qa']) {
        dir = join(dir, part)
        if (!existsSync(dir)) mkdirSync(dir)
        if (!lstatSync(dir).isDirectory()) throw new Error('验收目录须为真实目录。')
    }
    const tag = new Date().toISOString().replace(/[^0-9]/g, '').slice(0, 14)
    return mkdtempSync(join(dir, 'check-' + tag + '-'))
}

export function action(group, id, title, detail, steps, execute, caution = false) {
    return { group, id, title, detail, steps, execute, caution }
}
