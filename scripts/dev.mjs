import { createInterface } from 'node:readline/promises'
import { list, select } from './dev/menu.mjs'
import { items, title } from './dev/actions.mjs'
import { root, run, scratch, win } from './dev/run.mjs'

async function main(args) {
    process.chdir(root)
    if (args.length === 1 && ['--help', '--list', '-h'].includes(args[0])) return list(title, items)
    const commands = args.filter(x => x !== '--plan')
    if (args.length - commands.length > 1 || commands.length > 1) throw new Error('每次只选择一个命令。请用 --list 查看。')
    const id = commands[0]
    const picked = id ? { action: items.find(item => item.id === id) } : await select(title, items)
    if (!picked) return
    if (!picked.action) throw new Error('没有这个命令。请用 --list 查看。')
    const { action } = picked
    const desktop = win && ['check', 'windows-qa', 'windows-release-qa'].includes(action.id)
    if (!desktop || !process.env.NATIVE_QA_DESKTOP) console.log('\n' + title + '  /  ' + action.title + '\n' + action.detail + '\n')
    if (picked.plan || args.includes('--plan')) {
        if (desktop) console.log('  独立 Windows 桌面 · 隔离不可用时停止')
        console.log(action.steps.map((line, i) => '  ' + (i + 1) + '. ' + line).join('\n'))
        return
    }
    const runner = ['-NoLogo', '-NoProfile', '-NonInteractive', '-File', 'scripts/dev/desktop.ps1']
    if (desktop) {
        if (!process.env.NATIVE_QA_DESKTOP) {
            return run('pwsh', [...runner, '-Action', action.id, '-Folder', scratch()])
        }
        // An environment variable alone never grants permission to run on the input desktop.
        run('pwsh', [...runner, '-Probe'])
    }
    await action.execute()
}

main(process.argv.slice(2)).catch(async error => {
    console.error('\n' + error.message)
    process.exitCode = 1
    if (process.argv.length === 2 && process.stdin.isTTY && process.stdout.isTTY) {
        const input = createInterface({ input: process.stdin, output: process.stdout })
        try { await input.question('\n按回车键关闭…') } finally { input.close() }
    }
})
