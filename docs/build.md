# 多平台打包与验证

从仓库根目录运行命令。运行墨页只需对应平台的程序。构建辅助文件位于 `target/`，成品位于 `dist/`。

## 开发菜单与隔离验收

Windows 下的 `windows-qa`、`windows-release-qa` 和 `check` 在独立的 Win32 桌面中执行。每次创建新桌面，校验成功才启动任务，退出后回收本次进程和桌面。不会切换当前输入桌面。需要 PowerShell 7.4+ 和创建桌面的权限，隔离失败时停止。日志写入 `target/qa/check-*/desktop.log`，截图位置见日志。直接运行 `scripts/check/` 下的 Windows 验收脚本也使用独立桌面。手动启动的 `dev` 和 `sandbox` 会在当前桌面显示窗口，后者只隔离数据。

独立桌面不启动资源管理器。托盘菜单可以在测试窗口中绘制，系统托盘图标的显示和清理需在有桌面外壳的环境另验。日志可能包含托盘图标清理提示。

在仓库根目录执行 `.\scripts\dev.ps1` 或 `node scripts/dev.mjs`。菜单使用 Node.js 20 及以上，在 Windows 中按 1 再按回车启动开发版，日常启动使用系统自带的 Windows PowerShell 5.1。自动验收和打包需要 PowerShell 7.4 及以上。用 ↑ ↓ 或行首快捷键定位，按 Enter 执行，P 预览，Q 或 Esc 退出。交互模式出错会保留提示，按回车关闭。没有交互终端且未指定命令时只列命令。

```powershell
.\scripts\dev.ps1 -List
.\scripts\dev.ps1 -Action dev
.\scripts\dev.ps1 -Build    # 直接编译并启动，跳过菜单
.\scripts\dev.ps1 windows-qa -Plan
node scripts/dev.mjs linux-qa --plan
node scripts/dev/test.mjs
```

| 命令 | 数据与行为 |
| --- | --- |
| `dev` | 增量编译，使用 `LEAFNOTE_DATA` 或 `local/dev-data/`。 |
| `sandbox` | 当前桌面开窗，固定使用 `local/sandbox/`，保留复现现场。 |
| `sticky` | 使用开发目录打开便签，等同于直接参数 `-Sticky`。 |
| `check` | 检查资源和地图，运行格式检查、工作区测试与 Clippy。 |
| `windows-qa` | 每轮新建 `target/qa/check-…/`。使用 qa 功能编译，检查安装向导和主界面，保留 PNG 截图。 |
| `windows-release-qa` | 使用本机可信的完整 `dist/` 和对应构建目录，先核对源码与文件摘要，再隔离运行。检查安装包完整性、三种语言、便签编辑与贴边收放，安装向导在实际安装前退出。 x64 主机同时检查 x86。测试数据库由 Rust 单元测试生成当前选项，需要 Rust 工具链和含 node:sqlite 的 Node.js。 |
| `linux-build` | 在 Linux 上用本机架构生成 DEB 和便携包。 |
| `linux-qa` | 在 Linux 上比较两个包的可执行文件，再启动独立的 X11 会话，检查菜单文件、窗口操作，保存截图和进程采样。 |
| `linux-verify` / `linux-sign` | 用公开指纹校验发布文件，或用发布者的本地私钥签名并复验。 |
| `source` / `verify` | 单独归档到 `target/source/`，或检查 `dist/` 中完整的 Windows 和 macOS 包。 |
| `harmony` | 使用鸿蒙电脑工具链构建未签名 HAP。 |

命令行直接执行 `node scripts/dev.mjs <命令>`，追加 `--plan` 只显示执行步骤。终端交互、任务定义和平台验收分别维护在 [scripts/dev/](../scripts/dev/)。仅本机使用的配置写在忽略的 `local/dev.json`，同名设置优先于环境变量。可选项为 `APP_SIGNING_HOME`、`LINUX_ARCH`、`LINUX_DIST`。签名目录使用绝对路径。本机配置不写密码。

Linux 界面检查另需 Xvfb、xauth、Openbox、dbus-run-session、xdotool、xprop、ImageMagick、Vulkan 驱动与中文字体。用 `linux-build` 生成的包可直接验收，也可将 `LINUX_DIST` 指到本次的包目录。窗口测试在虚拟显示器内发送输入。WSLg、托盘和系统媒体会话需要单独验证。

## 完整字体与窗口验收

[霞鹜文楷](https://github.com/lxgw/LxgwWenKai/releases/tag/v1.530)与 [Mochi Mono](https://github.com/Euphrosina/mochi-mono) 两个 Regular 原文件合计 33.13 MiB。桌面程序内置约 11.26 MiB 的无损压缩数据。文楷按字形数据的类型重新排列字节，读入时还原原始顺序。Mochi Mono 直接压缩。两者都保留字形、布局表和元数据。每个进程按需注册字体，多窗口复用已加载的字库。切换后两套可能同时驻留至应用退出。

运行 `node scripts/package/fonts.mjs` 可离线验证两个原文件的 SHA-256。复现压缩资源时，将原始的 `LXGWWenKai-Regular.ttf`、`MochiMono-Regular.otf` 放进同一目录，执行 `node scripts/package/fonts.mjs --pack <目录>`。更换字体版本需要同步核对布局、长度和摘要。

`windows-release-qa` 在独立桌面运行 [窗口按钮检查](../scripts/check/captions.ps1)，分别发送客户区和非客户区点击。检查最大化、还原、最小化、关闭确认和 Esc 取消。Linux 在独立 X11 会话中检查同一组窗口动作。macOS 使用系统原生窗口按钮。

## Linux 签名与校验

校验入口使用仓库中的[发布公钥](../scripts/signing/linux.asc)和[固定指纹](../scripts/signing/linux.fingerprint)。保留文件名、相对路径、同名 `.asc` 签名及产品的 `SHA256SUMS.txt` 清单。 发布指纹为 `E15B 1CFE 5B1D 15F9 8772 8D66 6F1F F164 8B69 6B36`。

```sh
node scripts/package/sign-linux.mjs verify amd64 dist
```

需要 Node.js、GnuPG 和 gpgv。架构参数选择 `amd64` 或 `arm64`，最后一个参数可以指向单独的 Linux 交付目录。验证时依次检查文件、清单和签名。只校验无需私钥。发布者将 `verify` 换成 `sign`，在受信任环境读取本机密钥环。发布密钥默认位于本项目的 `local/signing/linux/`。CI 可用 `APP_SIGNING_HOME` 指定包含 `linux/` 的签名根目录。

## 本地启动

只看界面时，解压 `dist/` 里对应架构的便携包，双击其中的应用。保留旁边的 `data/` 目录。

在 Windows PowerShell 5.1 或 PowerShell 7 里，从项目根目录任选一条命令。如果已在 `scripts` 目录，把 `.\scripts\dev.ps1` 简写为 `.\dev.ps1`。

```powershell
.\scripts\dev.ps1 -Action dev    # 编译最新源码并打开主窗口
.\scripts\dev.ps1 -Sticky        # 编译后打开便签
.\scripts\dev.ps1 -Build -WhatIf # 预览编译命令及数据目录
.\scripts\dev.ps1 -Build:$false  # 打开 target/debug 下的已有版本
```

修改源码后先退出开发版主窗口和便签，再运行[开发脚本](../scripts/dev.ps1)。Cargo 会复用已编译的依赖。脚本启动 Cargo 本次返回的程序。指定目标架构时会使用对应子目录的程序，编译失败或有多个目标时会停止。`-Build:$false` 只打开默认 `target/debug/` 里的已有程序。默认数据目录为 `local/dev-data/`，可通过 `LEAFNOTE_DATA` 指定独立绝对路径。

**打包前请退出开发版。** `scripts/package/` 下的 `all.ps1`、`windows.ps1` 和 `macos.ps1` 会先清空本仓的 `dist/` 和 `local/dev-data/`，包含其中的测试笔记与设置。多架构用 `all.ps1` 一次构建，整批只清理一次。可以用 `./scripts/lib/reset-package.ps1 -WhatIf` 查看范围。日常开发启动、`-Lint`、源码归档与验包均保留这些目录。

## 脚本目录

| 目录 | 用途 |
| --- | --- |
| [scripts/](../scripts/) | 开发启动和源码地图查询 |
| [package/](../scripts/package/) | Windows、macOS、Linux 打包，许可、产物校验和源码归档 |
| [check/](../scripts/check/) | 语言、文档、图片、许可检查，窗口交互和性能测量 |
| [lib/](../scripts/lib/) | 脚本共用的工具和平台实现 |

## 工具与资源

- Rust 使用当前稳定版工具链、2024 edition 和仓内 `Cargo.lock`。开发时 Cargo 会按需下载依赖。准备离线校验所有目标时，先执行 `cargo fetch --locked`。脚本使用 Node.js 标准库，无需安装前端依赖。
- Windows 使用 MSVC 工具链、Visual Studio C++ 构建工具、Windows SDK、PowerShell 7.4 及以上。按目标架构安装相应库。交叉构建脚本会按需准备缺少的标准库及工具，首次需要网络和可用的 `curl.exe`、`tar.exe`。
- Mac 原生构建需要 PowerShell 7.4 及以上、Xcode、命令行工具以及相应架构的 Rust 工具链。部署目标为 macOS 12。

```powershell
node scripts/check/plugins.mjs
node scripts/check/locales.mjs
node scripts/check/docs.mjs
node scripts/package/notices.mjs --check
node scripts/package/notices.mjs --list
node scripts/package/verify-native.mjs
node sourcemap/map.mjs check
```

`node scripts/package/notices.mjs --check` 按七个目标核对离线声明与根目录 GPLv3 全文。更新依赖、许可或图标后，执行 `node scripts/package/notices.mjs` 重新生成随包的离线声明，再构建程序。用 `node scripts/package/notices.mjs --print` 查看内容。项目许可来自根目录 [LICENSE](../LICENSE)，第三方许可随各自的资源保留。

## 增加界面语言

1. 在 [languages.tsv](../locales/languages.tsv) 的末尾添加 Rust 枚举名、BCP 47 语言标签和语言自称。以制表符分列，使用 UTF-8。第一列语言保留简体中文，作为界面原文及默认回退。应用先匹配完整标签，再匹配主语言。
2. 在 [locales](../locales/) 内的各词表追加同名标签列和翻译，顺序与语言表一致。保留 `{0}`、`{1}` 等编号，允许按目标语序调整位置。换行、制表符和反斜杠使用 `\n`、`\t`、`\\`。新文案在所在模块调用 `tr` 或 `tf`，持久显示的错误保存 `Message` 并在绘制时翻译。文件名、正文、用户自定义名称和许可原文按原值传递。
3. [构建脚本](../src/i18n/build.rs) 在编译时生成程序和精简启动器两份静态表，校验语言顺序、重复词条和占位符。Windows 使用相同词表生成 PE 名称资源，语言标签须能转换到唯一的系统语言 ID。macOS [打包脚本](../scripts/lib/mac-resources.mjs) 生成对应的 `.lproj/InfoPlist.strings` 并纳入签名。应用名、安装向导名与启动阶段的错误放在 [launcher.tsv](../locales/launcher.tsv)。
4. 运行 `node scripts/check/locales.mjs` 检查漏译、未使用的文案和变量占位符。核对 GPUI 组件的内置菜单、窄窗口换行和安装向导。调试构建启用 `qa` 后，可设置 `LEAFNOTE_QA_LOCALE=ja-JP` 或 `en-US` 再运行 `--snapshots` 和 `--snap-setup`，在 `target/qa/` 下查看结果。正式构建忽略该变量。

切换语言不应写入文件关联或登录项。修改应用的文件类型时，同步检查 [扩展名列表](../src/storage/index.rs)、[平台实现](../src/platform/associations/) 和 [macOS 类型声明](../scripts/lib/mac-types.mjs)。

## Windows 安装版与便携版

单独构建时选择对应的命令。Windows 10 和 11 共用同架构成品。

```powershell
./scripts/package/windows.ps1 -Arch x64
./scripts/package/windows.ps1 -Arch arm64
./scripts/package/windows.ps1 -Arch x86
```

| 参数 | Rust 目标 | 对应设备 |
| --- | --- | --- |
| `x64` | `x86_64-pc-windows-msvc` | Intel 或 AMD 64 位 |
| `arm64` | `aarch64-pc-windows-msvc` | Windows on ARM |
| `x86` | `i686-pc-windows-msvc` | 32 位 Windows 10 |

Windows 打包启用 `packed-setup`。组装后的完整程序在 `target/<Rust 目标>/package/`。请从 `dist/` 取安装程序和便携 ZIP，编译目录里的中间文件尚未组装。安装向导与主程序共用内置字库，便携 ZIP 仅包含程序和数据目录标记。

**升级验证**　欢迎页先检查默认目录和系统登记，自选路径也要验证安装记录和程序文件。写入前取得安装锁并完整复查，检测超时则不写入。同版本、降级、多份安装、架构不符时均不能覆盖。向导只会在用户确认后关闭已核对路径和启动身份的进程。升级程序先在同卷暂存并校验，切换时保留原文件，提交失败会尝试恢复。测试使用隔离目录，检查更新成功、取消、替换冲突、提交失败和另一份同名程序仍在运行的情况。

**安装与便携互斥。** 两种标记同时存在会阻止程序启动及卸载。复制、摘要核对和卸载前均校验目标。Windows 延迟移除程序时还会复查标记。升级和误覆盖恢复见[用户指南](../README.md#更新与冲突恢复)。

**区分两种检查。** `--verify-package` 只解出并验证载荷。`-PackageOnly` 还会检查截断和损坏副本，以及非法路径和双标记下主程序的退出码。它不会打开安装向导。完整启动验收需要在单独的交互桌面运行 `smoke-setup.ps1`。它核对安装包与构建输出，使用 `target/wizard-*/` 下的临时目录，等窗口出现、确认名称与按钮后取消，并检查解压目录已移除。正常取消返回 0，程序启动、字体初始化或创建窗口失败返回非零。向导从未成功打开也属于失败。

## macOS 安装版与便携版

在 Mac 上执行以下命令，使用本机 Rust 工具链的架构，生成安装向导 DMG 和便携 ZIP。

```powershell
pwsh -NoProfile -File scripts/package/macos.ps1
```

入口需要 PowerShell 7.4 以上，`all.ps1` 在 Mac 上默认构建主机架构。也可以给 `macos.ps1` 传入 `-Arch arm64` 或 `-Arch x86_64` 指定已准备好 Rust 标准库的目标。脚本使用 `plutil`、`codesign`、`hdiutil`、`ditto` 与 `unzip`。默认临时签名，`LEAFNOTE_SIGN_IDENTITY` 可指定钥匙串中已有的签名身份。公证需另行完成。

在 Windows 上交叉构建时，每个架构生成一个向导 ZIP 和一个便携 ZIP。

```powershell
./scripts/package/macos.ps1 -Arch arm64
./scripts/package/macos.ps1 -Arch x86_64
```

在 Windows 上，`macos.ps1` 使用独立 PowerShell 进程运行 `scripts/lib/apple-cross.ps1`。本地 Rust 驱动直接调用 Zig 的 C、C++ 与归档工具，SDK 和缓存保存在 `target/apple-cross/`。使用 `-Lint` 可单独检查目标代码。

`LeafNote Setup.app` 为独立引导程序。它核对签名和资源，解出对应架构的编辑器并进入安装流程。程序目录中的 `Uninstall.app` 使用独立签名，双击只打开卸载向导。只有编辑器声明文稿类型。Windows 上的交叉构建不覆盖 Finder、授权框、登录项及真实显示器边缘行为，需要在 Mac 上单独验证。

## 全套构建、校验和源码

Windows 的全量入口会生成五组发行包、源码包与校验和并自动复验。也可用 `-WindowsOnly` 或 `-MacOnly` 选择平台，单平台构建只输出本批产物。校验会对比构建目录与成品，请等验证完成再清理缓存。

```powershell
./scripts/package/all.ps1

# 只复验，不重新生成清单
./scripts/package/verify-release.ps1 -CheckManifest
```

校验覆盖 Windows PE 架构、安装载荷、便携内容、两个 Mac 架构的 Mach-O 与包结构、签名页摘要及许可。源码脚本按白名单打包并逐文件复核，生成 `LeafNote-Source.zip` 和 `SHA256SUMS.txt`。发布二进制文件时同步提供对应源码。开发数据、个人笔记、临时截图和本地测量报告不进入源码包。

## 运行验证

Windows 主窗口与设置页从左到右显示图标、本地化应用名、细线和「新建便签」。图标左边距为 10，分隔线两侧各留 10 个逻辑像素。新建按钮的点击范围为 30 × 30，标题栏中部留给窗口拖动。独立便签左侧为返回和置顶，文档名居中。macOS 保留原生交通灯和居中标题。主窗口右侧提供语言、明暗和设置。便签只保留明暗切换，第二行以图标提供新建与打开。Windows 另有分隔线与三个系统窗口按钮。

向导跟随系统明暗。Windows 向导左侧只显示图标和本地化应用名，右侧只有三个系统窗口按钮。macOS 向导保留左侧交通灯，名称居中。全新安装时底部显示四步进度，语言选择在向导标题右侧，切换时同步更新系统窗口名。系统显示名、引导器错误框与标题栏只显示本地化应用名。安装包文件名保留 `Setup` 以便区分，界面正文显示安装或卸载的步骤名称。

「登录时启动」在常规设置与向导中共用 [startup_choices](../src/ui/chrome.rs)。三项按「关闭 / 常规 / 高优先级」排列，宽度为 50 / 72 / 104，高度 30，间隔 2，字号 13。组宽 230，切换选中项时保持不动。[布局测试](../src/ui/tests/bars.rs)覆盖 800 × 544 的最小主窗口，[向导检查](../scripts/check/smoke-setup.ps1)逐次点击并检查填色。426 宽的便签使用紧凑标题栏，设置从主窗口打开。

工作区测试包含全局键冲突回滚、局部快捷键录制、代码主题和提示块的单项导入、列表拖动中断、右键菜单焦点、错误窗口复用、启动报告和配置导入。截图任务不会注册全局按键。跨程序呼出和系统快捷键占用需要在对应平台另行核对。

[资源实测与条件](performance.md)记录包体、安装文件、图片与空闲窗口的对照。设置 `$env:CARGO_BUILD_JOBS = "4"` 限制并发。调试版 `--features qa` 的 `--snapshots` 与 `--snap-setup` 在隐藏窗口中点击语言菜单、验证状态并保存画面。可用 `LEAFNOTE_QA_RUN` 指定 `target/qa/` 下仅含字母、数字和连字符的隔离子目录，用 `LEAFNOTE_QA_LOCALE` 设定 `zh-CN`、`en` 或 `ja`。Windows 设置 `LEAFNOTE_QA_RELEASE_SIZE=1` 后，向导截图显示同架构已组装的应用大小，示例路径只用于展示。

Windows 上只做无可见窗口的检查时，先构建安装包与调试 QA，使用下列命令。离屏采样只接受含 QA 场景的调试程序，预热并完成绘制后检查窗口不可见，静置约 10 秒。结果在 `target/idle-*/report.jsonl`，只适合比较同条件调试构建。

```powershell
./scripts/check/smoke-windows.ps1 -Arch x64 -PackageOnly
cargo build --locked --features qa --bin leafnote
./scripts/check/measure-hidden.ps1
./scripts/check/measure-hidden.ps1 -Cases long,tabs,folded,restored,setup
```

`folded` 和 `restored` 对隐藏便签调用窗口裁剪与展开逻辑。测试指定上边缘，不移动鼠标。两种场景都检查最后一帧的收放状态。`setup` 只绘制安装向导欢迎页的预览，不扫描安装目录或安装应用。

完成 Windows 打包后，可用 `cargo test --locked --features packed-setup --bin leafnote measure_release_install -- --ignored --nocapture` 测量同架构的临时部署。测试复制主程序，写入卸载器与安装记录，在移除后检查临时笔记。测 x86 时给 Cargo 加 `--target i686-pc-windows-msvc`，在可运行 x86 程序的主机执行。ARM64 的部署测试需在能运行 ARM64 程序的主机执行。

下列脚本会打开可见的原生窗口，请在专用交互桌面运行。基础测试见[项目说明](../README.md#构建与测试)。混合语法长文默认使用[嵌套样例](nesting.md)，可用 `LEAFNOTE_TEST_MARKDOWN` 指向自己的 UTF-8 样例副本。Windows 的交互检查和测量在打包后执行，使用独立测试目录。下方以 x64 为例，在可运行对应程序的机器上替换架构。

```powershell
./scripts/check/smoke-setup.ps1 -Arch x64 -Snapshot
./scripts/check/smoke-languages.ps1 -Arch x64
./scripts/check/smoke-interactions.ps1 -Arch x64
./scripts/check/smoke-windows.ps1 -Arch x64 -CheckInstaller -CheckSticky
./scripts/check/measure-windows.ps1 -Arch x64 -Seconds 10 -SecondWindow -IncludeFolded
./scripts/check/measure-windows.ps1 -Arch x64 -Seconds 10 -Cases pictures -SecondWindow
./scripts/check/measure-library.ps1 -Arch x64 -Count 2000 -Trials 3
./scripts/check/measure-operations.ps1 -Arch x64 -Trials 1
```

[便签交互检查](../scripts/check/smoke-windows.ps1)会等首个隐藏窗口关闭、独立便签显示文档标题后再测自定义边条。请让指针停在测试窗口外，松开鼠标按键。若 4.5 秒内没有收起，[检查脚本](../scripts/lib/sticky-probe.ps1)会报告客户区、工作区和指针相对位置。检查窗口是否已贴边及指针是否停在客户区内，再复核应用行为。

向导交互检查核对左侧图标、名称和右侧三个系统按钮，检查中间区域留空，在确认安装之前取消。[语言验证](../scripts/check/smoke-languages.ps1)依次使用所有界面语言，从命令行打开带中日文、空格和占位符的五类文件，检查多窗口标题和原文摘要，并在切换应用数据位置的样本上验证旧设置和原笔记库保持完整，不修改系统默认程序。默认交互检查不请求前台键盘焦点。资源测量建议在编译、索引和其他高负载任务结束后单独运行，区分启动峰值、空闲工作集、私有内存与压缩包大小。

## Linux

墨页使用 Rust 和 GPUI，支持 X11 和 Wayland 后端。程序和打包脚本使用同一套桌面代码。打包在目标架构的 glibc 系统上执行，生成 `.deb` 和便携 `.tar.xz`。支持的构建目标为 x86_64、aarch64。使用相同架构且能满足包依赖的发行版验证。Windows 和 macOS 的 PowerShell 打包入口单独维护。

开发环境需要当前稳定版 Rust、Node.js、系统编译工具、桌面协议和图形开发库。Debian 环境可按下列清单准备。运行时请安装可用的 Vulkan 驱动、中文字体及桌面文件选择器。插件目录在线刷新使用系统的 `/usr/bin/curl`，离线浏览和本地导入无需联网。

```sh
sudo apt-get install build-essential pkg-config cmake ninja-build libclang-dev \
  libfontconfig1-dev libfreetype-dev libxkbcommon-x11-dev libx11-xcb-dev libxcb1-dev \
  libx11-dev libwayland-dev libxrandr-dev libxi-dev libxcursor-dev libxext-dev \
  libxinerama-dev libxrender-dev libxfixes-dev libudev-dev libvulkan-dev libgtk-3-dev \
  libdbus-1-dev libssl-dev libsqlite3-dev libegl-dev libxdo-dev libgl1-mesa-dev \
  libasound2-dev libpulse-dev dpkg-dev xz-utils desktop-file-utils xdg-utils \
  nodejs curl fonts-noto-cjk
cargo test --locked --workspace --all-features
node scripts/package/linux.mjs
```

[打包脚本](../scripts/package/linux.mjs)会解析动态库依赖并验证输出。安装版由系统包管理器维护，默认数据目录为 `$XDG_DATA_HOME/leafnote`。便携版要连同 `data/portable.flag` 解压至可写目录。

验收时分别检查主窗口最小化、最大化、还原、边缘缩放和托盘。托盘依赖桌面环境提供 StatusNotifierItem 支持。便签贴边、置顶和收起使用 X11 窗口管理接口。全局热键和窗口定位需分别在 X11 与实际 Wayland 合成器验证。不要从 X11 的结果推断 Wayland 权限。

## 鸿蒙电脑

首次构建还需 `curl` 与 `tar`。[准备脚本](../harmony/prepare-brotli.mjs)下载固定版本的 [Brotli 1.2.0](https://github.com/google/brotli/releases/tag/v1.2.0)，核对 SHA-256 后只编译解码器。离线构建可将 `BROTLI_ARCHIVE` 指向同一份 `v1.2.0` 源码压缩包的绝对路径。HAP 里只存压缩字库。选择字体时，工作线程从资源流还原整份文件，再注册到当前进程并检查实际字形来源。

[ArkUI 页面](../harmony/entry/src/main/ets/pages/Index.ets)调用独立的 [Rust 核心](../harmony/core/src/lib.rs)。入口包含笔记列表、Markdown 编辑与预览、任务清单及文件导入导出。与桌面共享[插件清单](../plugins/catalog.tsv)及[校验代码](../src/domain/plugins/registry.rs)。GPUI 窗口与桌面系统集成不进入该 HAP。

准备 HarmonyOS SDK 5.1.0（API 18）、DevEco 构建工具、JDK 17、Node.js 和 Rust。配置 `DEVECO_SDK_HOME`，将 `ohpm`、`hvigorw` 加入 PATH。从仓库根目录执行以下命令。

```sh
rustup target add aarch64-unknown-linux-ohos
cargo test --locked --manifest-path harmony/core/Cargo.toml
export OHOS_NDK_HOME="$DEVECO_SDK_HOME/default/openharmony/native"
bash harmony/build.sh
```

[脚本](../harmony/build.sh)将 arm64 静态库和插件目录交给 Hvigor。产物位于 `harmony/entry/build/default/outputs/default/`。配置个人签名前为未签名 HAP。请在 DevEco 中选择自己的调试或发布签名，证书和本机配置留在仓库外。

## 签名备份与恢复

当前项目的签名材料放在 `local/signing/`，不随 Git、源码包和应用分发。备份工具使用 Windows 当前账户保护本地口令，依赖 PowerShell 7.4+ 和 Git for Windows 自带的 GnuPG。请在可信工作副本和私密终端操作。不要对项目执行会删除忽略文件的清理命令。

| 操作 | 在项目根目录运行 |
| --- | --- |
| 查看本地目录并初始化访问权限 | `pwsh -NoProfile -File scripts/signing/backup.ps1 -Init` |
| 首次备份已有签名材料 | `pwsh -NoProfile -File scripts/signing/backup.ps1 -Create` |
| 检查备份与当前签名身份 | `pwsh -NoProfile -File scripts/signing/backup.ps1 -Check` |
| 本人查看恢复码 | `pwsh -NoProfile -File scripts/signing/backup.ps1 -ShowRecoveryCode` |
| 从离线备份恢复 | `pwsh -NoProfile -File scripts/signing/backup.ps1 -Restore` |

1. 先执行检查，将 `local/signing/backup/leafnote-desktop-recovery.zip.gpg` 复制到其他存储介质。每个项目有独立恢复码。关闭录屏和终端转录后，使用查看命令并手动输入 `SHOW`，将恢复码存入独立的密码管理器。不要把码贴到命令参数、聊天、日志或工单中。
2. 在新机器的可信项目中先运行 `-Init`，把加密包按原文件名放回 `local/signing/backup/`。运行 `-Restore`，按提示输入恢复码，再执行 `-Check` 和发布包验签。已有签名目录不会被覆盖。
3. 私钥、口令与恢复码遗失可能导致无法发布更新。仅复制受当前 Windows 用户保护的 `.dpapi` 文件无法在另一账户恢复。请定期验证离线副本。
