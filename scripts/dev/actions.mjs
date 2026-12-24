import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { action, environment, node, root, run, win } from './run.mjs'
import { windowsQA, windowsReleaseQA } from './windows.mjs'

export const title = '墨页 · 桌面端'
const app = 'leafnote'
const data = 'LEAFNOTE_DATA'
const config = () => environment(['APP_SIGNING_HOME', 'LINUX_DIST', 'LINUX_ARCH'])

function launch(mode) {
    const env = config()
    const isolated = mode === 'sandbox'
    if (isolated) env[data] = join(root, 'local/sandbox')
    else env[data] ||= join(root, 'local/dev-data')
    if (win) {
        const args = ['-NoProfile', '-File', 'scripts/dev.ps1', '-Build']
        if (mode === 'sticky') args.push('-Sticky')
        return run('pwsh', args, { env })
    }
    const args = ['run', '--locked', '--bin', app, '--']
    if (mode === 'sticky') args.push('--sticky')
    run('cargo', args, { env })
}

function check() {
    for (const cmd of ['locales', 'plugins', 'docs']) run(node, ['scripts/check/' + cmd + '.mjs'])
    run(node, ['sourcemap/map.mjs', 'check'])
    run('cargo', ['fmt', '--all', '--check'])
    run('cargo', ['test', '--locked', '--workspace', '--all-features'])
    run('cargo', ['clippy', '--locked', '--workspace', '--all-features', '--all-targets', '--', '-D', 'warnings'])
}

const arch = process.arch === 'arm64' ? 'arm64' : 'amd64'
function signature(op) {
    const env = config()
    const target = env.LINUX_ARCH || arch
    const folder = env.LINUX_DIST || (existsSync('dist/LeafNote-Linux-' + target + '.deb') ? 'dist' : 'dist/linux')
    run(node, ['scripts/package/sign-linux.mjs', op, target, folder], { env })
}

export const items = [
    action('开发', 'dev', '启动开发版', '沿用开发数据，默认位于 local/dev-data。',
        ['增量编译 leafnote', '用本次编译的可执行文件启动'], () => launch('dev')),
    action('开发', 'sandbox', '启动数据沙盒', '在当前桌面打开窗口，测试数据固定保存在 local/sandbox。',
        ['忽略外部 ' + data, '编译并启动沙盒'], () => launch('sandbox')),
    action('开发', 'sticky', '打开开发版便签', '沿用开发版数据。', ['增量编译', 'leafnote --sticky'], () => launch('sticky')),
    action('验收', 'check', '检查与测试', '检查项目文件、格式、工作区测试与 Clippy。',
        ['核对源码地图和项目资源', 'cargo fmt --all --check', 'cargo test --locked --workspace --all-features', 'cargo clippy … -D warnings'], check),
    action('验收', 'windows-qa', 'Windows 界面验收', '在独立桌面检查原生窗口，将截图保存在 target/qa。',
        ['编译 qa 功能', '--snap-setup', '--snapshots'], () => windowsQA(config())),
    action('验收', 'windows-release-qa', 'Windows 发行包验收', '在独立桌面运行。检查安装包完整性和便签读写，安装向导在实际安装前退出。',
        ['核对本地完整发行包和源码清单', '检查窗口转发、便签编辑、贴边、三种语言和安装向导选项'], () => windowsReleaseQA(config())),
    action('验收', 'linux-qa', 'Linux 窗口验收', '本机 Linux · 核对包内文件，在虚拟 X11 桌面运行。',
        ['比较 .deb 与便携版，检查依赖、菜单文件', 'Xvfb + Openbox 验证启动、最大化、恢复与最小化', '保存截图与空闲进程数据'],
        () => run(node, ['scripts/dev/linux.mjs'], { env: config() })),
    action('验收', 'source', '独立源码归档', '按清单归档到 target/source，保留开发数据及 dist。',
        ['pwsh -File scripts/package/bundle-source.ps1 -SourceOnly'],
        () => run('pwsh', ['-NoProfile', '-File', 'scripts/package/bundle-source.ps1', '-SourceOnly'])),
    action('验收', 'verify', '检查 Windows 与 Mac 包', '核对完整产物、源码包和清单，不启动安装器。',
        ['pwsh -File scripts/package/verify-release.ps1 -CheckManifest'],
        () => run('pwsh', ['-NoProfile', '-File', 'scripts/package/verify-release.ps1', '-CheckManifest'])),
    action('构建', 'linux-build', '构建 Linux 安装包', '本机 Linux · 更新 dist 的当前架构包。',
        ['node scripts/package/linux.mjs'], () => run(node, ['scripts/package/linux.mjs'], { env: config() }), true),
    action('签名', 'linux-verify', '校验 Linux 签名', '核对公钥指纹、SHA-256 清单和每个包的签名。',
        ['node scripts/package/sign-linux.mjs verify <架构> <输出目录>'], () => signature('verify')),
    action('签名', 'linux-sign', '签署 Linux 包', '发布者专用 · 使用本地密钥并更新签名文件。',
        ['只对本产品的已知文件名签名', '复核清单、签名及发布者指纹'], () => signature('sign'), true),
    action('构建', 'harmony', '构建鸿蒙电脑 HAP', '需要 Bash 和 HarmonyOS 工具链，生成未签名 HAP。',
        ['bash harmony/build.sh'], () => run('bash', ['harmony/build.sh'])),
]
