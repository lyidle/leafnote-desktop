// Check the two packages in a private X server. Never send input to the user's display.
import { existsSync, mkdtempSync, openSync, closeSync, readFileSync, rmSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { spawn } from 'node:child_process'
import { tmpdir } from 'node:os'
import { setTimeout as wait } from 'node:timers/promises'
import { run, node, scratch } from './run.mjs'

const app = 'leafnote'
const name = 'LeafNote'
const capture = (file, ...args) => run(file, args, { stdio: ['ignore', 'pipe', 'inherit'], timeout: 12000 }).trim()

function inspect() {
    if (process.platform !== 'linux') throw new Error('请在安装了 Xvfb 的 Linux 终端运行 linux-qa。')
    const arch = process.arch === 'arm64' ? 'arm64' : 'amd64'
    const prefix = name + '-Linux-' + arch
    const base = resolve(process.env.LINUX_DIST || (existsSync('dist/' + prefix + '.deb') ? 'dist' : 'dist/linux'))
    const out = scratch()
    const temp = mkdtempSync(join(tmpdir(), app + '-qa-'))
    console.log('验收目录', out)
    try {
        const deb = join(base, prefix + '.deb')
        const archive = join(base, prefix + '-Portable.tar.xz')
        if (capture('dpkg-deb', '-f', deb, 'Package') !== app + '-desktop') throw new Error('软件包名称不符。')
        run('dpkg-deb', ['-x', deb, join(temp, 'pkg')])
        run('tar', ['-xJf', archive, '-C', temp])
        run('desktop-file-validate', [join(temp, 'pkg/usr/share/applications', app + '.desktop')])
        const exe = join(temp, name, app)
        run('cmp', [exe, join(temp, 'pkg/usr/bin', app)])
        if (capture('ldd', exe).includes('not found')) throw new Error('缺少运行依赖。')
        const env = { ...process.env, HOME: temp, XDG_CURRENT_DESKTOP: 'Openbox', GDK_BACKEND: 'x11',
            XDG_RUNTIME_DIR: temp, XDG_CONFIG_HOME: join(temp, 'config'), XDG_DATA_HOME: join(temp, 'data'),
            XDG_CACHE_HOME: join(temp, 'cache'), XDG_STATE_HOME: join(temp, 'state') }
        for (const key of ['DISPLAY', 'WAYLAND_DISPLAY', 'WAYLAND_SOCKET', 'DBUS_SESSION_BUS_ADDRESS', 'LEAFNOTE_DATA']) delete env[key]
        run('dbus-run-session', ['--', 'xvfb-run', '-a', '-s', '-screen 0 1440x970x24 -nolisten tcp',
            node, 'scripts/dev/linux.mjs', '--private-x11', temp, out], { env, timeout: 75000 })
    } finally {
        rmSync(temp, { recursive: true, force: true })
    }
}

async function probe(temp, out) {
    if (process.env.HOME !== temp || process.env.XDG_RUNTIME_DIR !== temp ||
        !/^:\d+$/.test(process.env.DISPLAY) || !process.env.XAUTHORITY?.includes('xvfb-run.')) {
        throw new Error('需要由 linux-qa 启动的临时 X11 会话。')
    }
    const log = openSync(join(out, 'linux.log'), 'w')
    const children = []
    const start = exe => {
        const proc = spawn(exe, [], { cwd: temp, stdio: ['ignore', log, log] })
        proc.on('error', err => console.error(err.message))
        children.push(proc)
        return proc
    }
    async function until(check, message) {
        for (let i = 0; i < 80; i++) {
            if (children.some(p => !p.pid || p.exitCode !== null || p.signalCode)) break
            const value = check()
            if (value) return value
            await wait(180)
        }
        throw new Error(message + '，请查看 ' + join(out, 'linux.log'))
    }
    try {
        start('openbox')
        await until(() => capture('xprop', '-root', '_NET_SUPPORTING_WM_CHECK').includes('window id'), '窗口管理器启动失败')
        const client = start(join(temp, name, app))
        const win = await until(() => {
            try {
                return run('xdotool', ['search', '--onlyvisible', '--pid', String(client.pid)],
                    { stdio: ['ignore', 'pipe', 'ignore'] }).trim().split('\n')[0]
            } catch { return null }
        }, '主窗口没有显示')
        await wait(3200)
        const state = () => capture('xprop', '-id', win, '_NET_WM_STATE')
        const size = () => capture('xdotool', 'getwindowgeometry', '--shell', win)
        const width = () => Number(size().match(/WIDTH=(\d+)/)[1])
        const click = offset => run('xdotool', ['mousemove', '--window', win, String(width() - offset), '17', 'click', '1'])
        run('import', ['-window', win, join(out, 'window.png')])
        const file = '/proc/' + client.pid
        const ticks = () => {
            const row = readFileSync(file + '/stat', 'utf8').split(' ')
            return Number(row[13]) + Number(row[14])
        }
        console.log(readFileSync(file + '/smaps_rollup', 'utf8').match(/^Pss:.+$/m)[0])
        const before = ticks()
        const from = performance.now()
        await wait(5000)
        const cpu = (ticks() - before) * 100000 / (performance.now() - from) / Number(capture('getconf', 'CLK_TCK'))
        console.log('5 秒空闲采样 · 单核', cpu.toFixed(2) + '%')
        run('xdotool', ['windowactivate', '--sync', win], { timeout: 5000 })
        const initial = width()
        // A first close request shows an inline decision. Check the visible
        // center, then cancel and make sure normal window controls work again.
        const center = () => run('import', ['-window', win, '-gravity', 'Center', '-crop', '340x140+0+0',
            '-resize', '34x14!', '-depth', '8', 'rgb:-'], { stdio: ['ignore', 'pipe', 'inherit'], encoding: 'buffer' })
        const pixels = center()
        const difference = () => {
            const now = center()
            if (now.length !== 34 * 14 * 3 || pixels.length !== now.length) throw new Error('窗口采样尺寸异常。')
            return now.reduce((sum, n, j) => sum + Math.abs(n - pixels[j]), 0) / now.length
        }
        click(17)
        await until(() => difference() > 3, '未显示关闭确认')
        await wait(350)
        run('import', ['-window', win, join(out, 'close-confirm.png')])
        run('xdotool', ['key', 'Escape'])
        await until(() => difference() < 2, '关闭确认未取消')
        click(51)
        await until(() => state().includes('MAXIMIZED_HORZ') && width() > initial, '最大化失败')
        await wait(600)
        run('import', ['-window', win, join(out, 'maximized.png')])
        click(51)
        await until(() => !state().includes('MAXIMIZED_HORZ') && width() === initial, '还原失败')
        await wait(500)
        run('xdotool', ['mousemove', '--window', win, String(initial - 2), '180',
            'mousedown', '1', 'sleep', '0.25', 'mousemove_relative', '--', '55', '0', 'sleep', '0.35', 'mouseup', '1'])
        await until(() => width() > initial, '窗口边缘缩放失败')
        await wait(400)
        click(85)
        await until(() => state().includes('HIDDEN'), '最小化失败')
        console.log('包内容、启动、关闭确认与取消、最大化、还原、缩放和最小化检查通过。')
    } finally {
        for (const proc of children.reverse()) if (proc.pid && proc.exitCode === null) proc.kill()
        closeSync(log)
    }
}

try {
    if (process.argv[2] === '--private-x11') await probe(process.argv[3], process.argv[4])
    else inspect()
} catch (error) {
    console.error(error.message)
    process.exitCode = 1
}
