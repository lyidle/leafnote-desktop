import { basename, join } from 'node:path'
import { mkdirSync, readdirSync } from 'node:fs'
import { run, scratch, win } from './run.mjs'

export function windowsQA(env) {
    if (!win) throw new Error('此验收需要 Windows 桌面。')
    const dir = scratch()
    const data = join(dir, 'data')
    mkdirSync(data)
    Object.assign(env, { TEMP: data, TMP: data, LEAFNOTE_DATA: data, LEAFNOTE_QA_RUN: basename(dir) })
    console.log('验收目录', dir)
    env.LEAFNOTE_QA_LOCALE = 'zh-CN'
    env.LEAFNOTE_NO_ACTIVATE = '1'
    const output = run('cargo', [
        'build', '--locked', '--features', 'qa', '--bin', 'leafnote', '--message-format=json-render-diagnostics'
    ], { env, stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 32 * 1024 * 1024 })
    const binaries = output.trim().split('\n').map(line => JSON.parse(line)).filter(
        r => r.reason === 'compiler-artifact' && r.target.name === 'leafnote' && r.executable)
    if (binaries.length !== 1) throw new Error('无法定位本次编译的验收程序。')
    for (const arg of ['--snap-setup', '--snapshots']) run(binaries[0].executable, [arg], { env, timeout: 300000 })
    const count = readdirSync(dir).filter(name => name.endsWith('.png')).length
    if (count === 0) throw new Error('未生成验收截图，请检查图形会话和编译目标。')
    console.log('已保存', count, '张截图 ·', dir)
}

export function windowsReleaseQA(env) {
    if (!win) throw new Error('请在 Windows 和可信任的完整发行目录中运行。')
    const targets = process.arch === 'x64' ? ['x64', 'x86'] : [process.arch === 'ia32' ? 'x86' : process.arch]
    run('pwsh', ['-NoProfile', '-File', 'scripts/package/verify-release.ps1', '-CheckManifest'], { env })
    for (const arch of targets) {
        run('pwsh', ['-NoProfile', '-File', 'scripts/check/captions.ps1', '-Arch', arch], { env })
        for (const [name, ...options] of [
            ['smoke-windows', '-CheckInstaller', '-CheckSticky'],
            ['smoke-interactions'], ['smoke-languages'], ['smoke-setup']
        ]) {
            run('pwsh', ['-NoProfile', '-File', 'scripts/check/' + name + '.ps1', '-Arch', arch, ...options], { env })
        }
    }
}
