#!/usr/bin/env node
// Authoring and review tool only. No plugin source is evaluated.
import { readFileSync, statSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const catalog = fileURLToPath(new URL('../../plugins/catalog.tsv', import.meta.url))
const header = 'id\tversion\tauthor\tname\tdescription\tkind\tcontent'
const kind = 'template'
const limit = 128 * 1024
const example = '# {{date}} · 回顾\\n\\n- [ ] 已完成\\n- [ ] 明天跟进\\n'

function requireField(ok, line, field) {
    if (!ok) throw new Error('第 ' + line + ' 行的 ' + field + ' 无效')
}

function validText(value, size) {
    return value.length > 0 && value.length <= size && value.trim() === value &&
        !/[\p{Cc}\u202A-\u202E\u2066-\u2069]/u.test(value)
}

function parse(text) {
    if (Buffer.byteLength(text) > limit) throw new Error('清单超过 128 KiB')
    const lines = text.split(/\r?\n/)
    if (!lines.at(-1)) lines.pop()
    if (lines[0] !== header) throw new Error('请检查列名、制表符及 UTF-8 编码，首行不要加 BOM')
    if (lines.length < 2 || lines.length > 65) throw new Error('每份清单允许 1 到 64 个插件')
    const entries = new Map()
    for (const [index, row] of lines.entries()) {
        if (!index) continue
        const at = index + 1
        const fields = row.split('\t')
        requireField(fields.length === 7, at, '列数')
        const [id, version, author, name, description, type, content] = fields
        requireField(id.length <= 64 && /^[a-z0-9-]+(?:\.[a-z0-9-]+)+$/.test(id) && !entries.has(id), at, 'id')
        requireField(/^[1-9]\d*$/.test(version) && Number(version) <= 2147483647, at, 'version')
        requireField(validText(author, 40), at, 'author')
        requireField(validText(name, 48), at, 'name')
        requireField(validText(description, 160), at, 'description')
        requireField(type === kind, at, 'kind')
        requireField(validText(content, 8192) && Buffer.byteLength(content) <= 8192 && !/[!<]/.test(content), at, 'content')
        entries.set(id, { author, row, version: Number(version) })
    }
    return entries
}

function read(path) {
    const file = resolve(path)
    const info = statSync(file)
    if (!info.isFile() || info.size > limit) throw new Error('请输入不超过 128 KiB 的清单文件')
    return parse(new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(readFileSync(file)))
}

function compare(next, previous) {
    for (const [id, item] of next) {
        const old = previous.get(id)
        if (!old || item.row === old.row) continue
        if (old.author !== item.author) throw new Error(id + ' 的作者不一致')
        if (item.version <= old.version) throw new Error(id + ' 修改后需要递增版本号')
    }
}

function main(args) {
    if (args[0] === '--example' && args.length <= 2) {
        const row = [args[1] ?? 'studio.example', 1, 'Studio', '工作回顾', '带日期和两项待办。', kind, example]
        const text = header + '\n' + row.join('\t') + '\n'
        parse(text)
        process.stdout.write(text)
        return
    }
    if (args.length > 2 || args.some(s => s.startsWith('--'))) {
        throw new Error('node scripts/check/plugins.mjs [清单.tsv] [上一版.tsv] 或 --example [插件标识]')
    }
    const entries = read(args[0] ?? catalog)
    if (args[1]) compare(entries, read(args[1]))
    console.log('通过校验，共 ' + entries.size + ' 个 墨页插件。')
}

try {
    main(process.argv.slice(2))
} catch (error) {
    console.error(error.message)
    process.exitCode = 1
}
