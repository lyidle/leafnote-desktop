import { list, select } from './dev/menu.mjs'
import { items, title } from './dev/actions.mjs'
import { root } from './dev/run.mjs'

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
    console.log('\n' + title + '  /  ' + action.title + '\n' + action.detail + '\n')
    if (picked.plan || args.includes('--plan')) {
        console.log(action.steps.map((line, i) => '  ' + (i + 1) + '. ' + line).join('\n'))
        return
    }
    await action.execute()
}

main(process.argv.slice(2)).catch(error => {
    console.error('\n' + error.message)
    process.exitCode = 1
})
