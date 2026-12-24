import { emitKeypressEvents, moveCursor, clearScreenDown } from 'node:readline'
import { stdin, stdout } from 'node:process'

export const keys = '123456789abcdefghijk'
const width = ch => ch.codePointAt(0) > 0xff ? 2 : 1
function crop(text, columns) {
    let value = ''
    for (const ch of text) {
        columns -= width(ch)
        if (columns < 0) break
        value += ch
    }
    return value
}

export function render(title, items, index, columns = 80, colors = true, limit = items.length) {
    const color = (code, text) => colors ? '\x1b[' + code + 'm' + text + '\x1b[0m' : text
    const size = Math.max(12, columns - 2)
    const fit = text => crop(text, size)
    const current = items[index]
    const start = Math.max(0, Math.min(items.length - limit, index - Math.floor(limit / 2)))
    const lines = [
        color('1;36', fit('  ' + title + '   /   开发工具')),
        color(90, '─'.repeat(Math.min(size, 66)))
    ]
    items.slice(start, start + limit).forEach((item, n) => {
        const i = n + start
        const active = i === index
        const prefix = (active ? '› ' : '  ') + keys[i] + '  '
        const row = prefix + item.group + '   ' + item.title
        const padded = row + ' '.repeat(Math.max(2, 36 - [...row].reduce((a, c) => a + width(c), 0)))
        lines.push(active ? color('1;36', fit(padded + item.id)) : fit(padded + item.id))
    })
    lines.push(color(90, '─'.repeat(Math.min(size, 66))))
    lines.push(color(current.caution ? 33 : 32, fit('  ' + current.detail)))
    lines.push(fit('  ↑ ↓ 选择   回车执行   P 预览   快捷键定位   Q 退出'))
    return lines
}

export function list(title, items) {
    console.log(title + '   /   开发工具')
    for (const item of items) console.log('  ' + item.id.padEnd(16) + item.title + '   ' + item.detail)
    console.log('node scripts/dev.mjs <命令> [--plan]    ·    --list 查看所有命令')
}

export function select(title, items) {
    if (!stdin.isTTY || !stdout.isTTY || process.env.TERM === 'dumb') {
        list(title, items)
        return
    }
    return new Promise(resolve => {
        const raw = stdin.isRaw
        let index = 0
        let lineCount = 0
        const draw = () => {
            const lines = render(title, items, index, stdout.columns, !('NO_COLOR' in process.env),
                Math.max(1, (stdout.rows || 24) - 7))
            if (lineCount) moveCursor(stdout, 0, -lineCount)
            clearScreenDown(stdout)
            stdout.write(lines.join('\n') + '\n')
            lineCount = lines.length
        }
        function finish(result) {
            stdin.off('keypress', keypress)
            stdout.off('resize', draw)
            stdin.setRawMode(raw)
            stdin.pause()
            stdout.write('\x1b[?25h')
            resolve(result)
        }
        function keypress(text, key = {}) {
            if (key.name === 'escape' || key.name === 'q' || (key.ctrl && key.name === 'c')) return finish()
            if (key.name === 'return' || key.name === 'enter' || key.name === 'p') {
                return finish({ action: items[index], plan: key.name === 'p' })
            }
            const direct = keys.indexOf(text)
            if (key.name === 'up') index = (index + items.length - 1) % items.length
            else if (key.name === 'down') index = (index + 1) % items.length
            else if (key.name === 'home') index = 0
            else if (key.name === 'end') index = items.length - 1
            else if (direct >= 0 && direct < items.length) index = direct
            else return
            draw()
        }
        emitKeypressEvents(stdin)
        stdout.write('\x1b[?25l')
        stdin.setRawMode(true)
        stdin.on('keypress', keypress)
        stdout.on('resize', draw)
        stdin.resume()
        draw()
    })
}
