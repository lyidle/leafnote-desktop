// INDEX.md 是唯一数据源。只读文件，按当前声明计算行号。
import { readFileSync, realpathSync, statSync } from 'node:fs';
import { join } from 'node:path';

const index = new URL('./INDEX.md', import.meta.url);
const root = realpathSync.native(new URL('../', index));
const args = process.argv.slice(2);
const check = args.length === 1 && args[0] === 'check';
const help = args.includes('--help') || args.includes('-h');
if (help || (!check && args.some(a => a.startsWith('--')))) {
    console.log('用法  node sourcemap/map.mjs [关键词 ... | check]\n无参数列出功能。多个关键词同时匹配，可搜功能、路径、符号和测试名。');
    process.exit(help ? 0 : 2);
}

const files = new Map();
const rows = [];
let section = '';
let symbols = 0;
let tests = 0;

// 仅识别地图使用的 Rust 声明。测试须有标准库或 GPUI 的 test 属性。
function locate(path, name, test) {
    if (!files.has(path)) {
        const file = join(root, path);
        if (!statSync(file, { throwIfNoEntry: false })?.isFile()) throw Error('找不到文件 ' + path);
        if (realpathSync.native(file) !== file) throw Error('请核对大小写或路径重定向 ' + path);
        files.set(path, path.endsWith('.rs') ? readFileSync(file, 'utf8').split(/\r?\n/) : null);
    }
    const lines = files.get(path);
    if (!lines && !name) return path;
    if (!lines) throw Error('Rust 符号应链接到 .rs 文件 ' + path);
    if (!/^(?:[a-zA-Z_]\w*::)?[a-zA-Z_]\w*$/.test(name)) throw Error('缺少有效的 Rust 符号 ' + path);
    const [symbol, owner] = name.split('::').reverse();
    const decl = new RegExp('^\\s*(?:pub(?:\\([^)]+\\))?\\s+)?(?:async\\s+)?(?:extern\\s+"C"\\s+)?(?:fn|struct|enum|const|type)\\s+' + symbol + '\\b');
    const hits = [];
    let impl;
    for (const [i, line] of lines.entries()) {
        // Type::method 只匹配本项目的顶层 impl Type 块。
        if (/^(?:impl\b|})/.test(line)) impl = line.match(/^impl\s+(\w+)\s*\{/)?.[1];
        if ((owner && impl !== owner) || !decl.test(line)) continue;
        if (test) {
            let j = i - 1;
            while (j >= 0 && /^\s*#\[(?:ignore|cfg)\b/.test(lines[j])) j--;
            if (!/^\s*#\[(?:gpui_kit::|::core::prelude::v1::)?test\]/.test(lines[j])) continue;
        }
        hits.push(path + ':' + (i + 1));
    }
    if (!hits.length) throw Error(path + ' 未找到' + (test ? '测试 ' : '声明 ') + name);
    if (test) tests++;
    else symbols++;
    return hits.join('、') + '  ' + name;
}

function links(cell, test = false) {
    const results = [];
    const rest = cell.replace(/\[([^\]]+)\]\(\.\.\/((?:[\w-]+\/)*[\w.-]+)(?: "(\w+)")?\)/g,
        (_, label, path, title) => {
            const name = test ? title : label.match(/^`(.+)`$/)?.[1];
            const target = locate(path, name ?? '', test);
            results.push(target + (title ? '  ' + label : ''));
            return '';
        });
    if (!results.length || /[^\s→、／]/.test(rest)) throw Error('请检查链接格式 ' + cell);
    return results;
}

for (const [i, line] of readFileSync(index, 'utf8').split(/\r?\n/).entries()) {
    if (line.startsWith('## ')) section = line.slice(3).trim();
    try {
        if (!line.startsWith('|')) {
            for (const link of line.match(/\[[^\]]+\]\([^)]*\)/g) ?? []) links(link);
            continue;
        }
        if (/^\|\s*(?:功能\s*\||---)/.test(line)) continue;
        const cells = line.split('|').map(s => s.trim());
        if (cells.length !== 5 || cells[4] || !cells[1]) throw Error('需要功能、入口、验证三列');
        rows.push({ section, feature: cells[1], code: links(cells[2]), tests: links(cells[3], true), line });
    } catch (error) {
        console.error('sourcemap/INDEX.md:' + (i + 1), error.message);
        process.exitCode = 1;
    }
}

if (!rows.length) {
    console.error('未找到有效的功能行');
    process.exitCode = 1;
} else if (check) {
    if (!process.exitCode) console.log('校验通过，%d 项功能，%d 个文件，%d 处源码符号，%d 处测试。', rows.length, files.size, symbols, tests);
} else {
    const terms = args.join(' ').toLowerCase().replaceAll('\\', '/').split(/\s+/);
    const matchesAll = text => terms.every(t => text.toLowerCase().includes(t));
    const primary = rows.filter(r => matchesAll(r.feature));
    const matches = primary.concat(rows.filter(r => !matchesAll(r.feature)
        && matchesAll(primary.length ? r.line : r.section + ' ' + r.line)));
    for (const row of matches) {
        console.log(row.section + ' · ' + row.feature);
        if (args.length) {
            for (const ref of row.code) console.log('  源码  ' + ref);
            for (const ref of row.tests) console.log('  验证  ' + ref);
        }
    }
    if (!matches.length) {
        console.error('没有匹配项，可不带参数查看功能列表。');
        process.exitCode = 1;
    }
}
