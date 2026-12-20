<h1 align="center"><img src="docs/cover.svg" width="100%" alt="墨页 · 本地 Markdown 笔记和桌面便签"></h1>

<p align="center">
  <strong>简体中文</strong> · <a href="docs/README_EN.md">English</a> · <a href="docs/README_JA.md">日本語</a>
</p>

<p align="center">
  把正在写的 Markdown 笔记贴到桌面上。<br>
  在便签里打个勾，主窗口里的清单也会同步更新。
</p>

<p align="center"><img src="docs/badges.svg" width="376" alt="Windows · macOS · Rust · GPUI · GPLv3"></p>

<p align="center">
  <a href="#安装与便携版">安装与便携版</a> ·
  <a href="#从一篇笔记开始">快速上手</a> ·
  <a href="#文件与拖拽">文件与拖拽</a> ·
  <a href="#写作">写作</a> ·
  <a href="#便签与主题">便签与主题</a> ·
  <a href="#数据与迁移">迁移</a> ·
  <a href="#构建与测试">开发</a> ·
  <a href="docs/performance.md">实测</a> ·
  <a href="sourcemap/INDEX.md">源码地图</a> ·
  <a href="LICENSE">GPLv3</a>
</p>

![墨页主窗口中的文件平铺和 Markdown 实时预览](docs/tiles.png)

## 从一篇笔记开始

1. 选「打开文件夹」，把已有的 Markdown 目录当作笔记库。也可以直接新建笔记，文件保存在本地。
2. 切到「实时预览」，在排版后的正文里输入。点击任务框打勾，双击 `[!TIP]` 中的 `TIP` 修改提示块类型。
3. 在文件列表里右键选「用新便签打开」。把便签拖到屏幕左、上、右边缘，收起后移到边条即可展开。

应用、便签、图片画廊和安装向导都由 Rust 与 GPUI 原生绘制，共用霞鹜文楷，无需 WebView 或独立数据库。

## 安装与便携版

项目处于首次发布前的开发阶段。下表对应本地构建的 `dist/` 目录。下载或复制时，在同一批文件中查找 `SHA256SUMS.txt` 和对应源码 `LeafNote-Source.zip`。

| 系统 | 安装向导 | 便携版 |
| --- | --- | --- |
| Windows 10 22H2 / 11，Intel 或 AMD 64 位 | `LeafNote-Windows-x64-Setup.exe` | `LeafNote-Windows-x64-Portable.zip` |
| Windows 10 22H2 / 11，ARM64 | `LeafNote-Windows-arm64-Setup.exe` | `LeafNote-Windows-arm64-Portable.zip` |
| Windows 10 22H2，32 位 | `LeafNote-Windows-x86-Setup.exe` | `LeafNote-Windows-x86-Portable.zip` |
| macOS 12 及以上，Apple 芯片 | `LeafNote-macOS-arm64-Setup.zip` | `LeafNote-macOS-arm64-Portable.zip` |
| macOS 12 及以上，Intel | `LeafNote-macOS-x86_64-Setup.zip` | `LeafNote-macOS-x86_64-Portable.zip` |

在 Windows「设置 → 系统 → 关于 → 系统类型」或 Mac「关于本机」查看架构。安装包和便携包任选其一。

- **安装版**只为当前用户安装。Windows 运行安装程序，可选桌面和开始菜单快捷方式。Mac 解压后打开 `LeafNote Setup.app`。在位置页直接编辑路径，或用右侧的「选择文件夹」。安装完成后可以复制路径或点「打开」。
- **便携版**单独提供 ZIP。解压到可写目录，运行 `LeafNote.exe` 或 `LeafNote.app`，保留旁边的 `data/portable.flag`。需要登录启动或文件关联时，在应用设置中开启。
- **验证范围**为 Windows 11 x64 上的原生 x64 和 WOW64 下的 x86。Windows 需要 Direct3D 11 和 DirectWrite。Windows 10、原生 32 位 Windows、Windows ARM64 和两类 Mac 仍待对应设备实测。本地 Windows 包未做发布者签名，Mac 使用临时签名、未经 Apple 公证。系统可能提示或阻止启动。请从可信来源获取程序并核对 `SHA256SUMS.txt`。

| 选择三个位置 | 决定登录启动和文件关联 |
| --- | --- |
| ![在安装向导中分别选择程序、笔记库和设置位置](docs/setup-folders.png) | ![安装向导的启动方式与文件关联选项](docs/setup-startup.png) |

选好程序和数据的**父文件夹**后，向导分别使用其中的 `LeafNote` 和 `LeafNote Data`。选已有笔记库时，直接选存放笔记的文件夹。沿用默认笔记库时，向导会把它放到数据目录下的 `Notes`。

### 关闭窗口与卸载

首次关闭主窗口时，可以选择直接退出，或隐藏窗口并保留打开的笔记和便签。取消会保留窗口，下次关闭时再询问。可在「设置 → 通用」更改。Windows 左键点击托盘图标可恢复主窗口，右键打开菜单。Mac 点击菜单栏图标可打开墨页、新建便签、打开设置或退出。

安装版在程序目录附带 `Uninstall.exe`（Windows）或 `Uninstall.app`（Mac），也可以从「设置 → 关于墨页 → 卸载向导」进入。卸载前请保存笔记并关闭便签。

| 选择 | 清理范围 |
| --- | --- |
| 程序文件 | 移除墨页和卸载入口，同时清理系统集成 |
| 系统集成 | 清理本实例的登录项，以及 Windows 上的快捷方式、卸载登记和自有文件关联 |
| 应用数据 | 默认保留。勾选后清理设置、搜索索引和日志，笔记和附件始终保留 |

取消勾选「程序文件」即可单独清理其他项目。清理设置后，自选笔记库可从原文件夹重新打开。

### 更新与冲突恢复

**请把安装版和便携版放在不同文件夹。** 安装版由 `.leafnote-install.json` 记录程序位置和摘要，便携版由 `data/portable.flag` 标记。发现两者并存时，墨页会停止启动和卸载，避免切换笔记库或误删程序。

- **更新安装版**　打开同一架构的新版安装包，确认已安装版本和位置后点「升级」。向导保留笔记库、设置、登录启动和文件关联。同版、低版本安装包或多份安装都不能覆盖当前程序。自选位置没有被识别时，可以在位置页指定原安装目录。
- **运行中的墨页**　升级或卸载前先保存笔记和便签。窗口隐藏到托盘或菜单栏后程序仍在运行。点「取消」可以返回上一步，点「强制关闭并继续」会关闭该安装位置的墨页，可能丢失尚未保存的内容。
- **更新便携版**　退出程序，解压到空目录。备份后按[数据与迁移](#数据与迁移)转移原便携数据，保留原副本直到核对完毕。
- **已经混用**　退出程序，完整备份后把安装目录中的便携 `data` 文件夹移到独立位置。若程序也被覆盖，先保留被替换的文件，再从原安装同一次构建的可信副本还原 `LeafNote.exe` 或完整 `LeafNote.app`。卸载仍会校验原摘要。没有匹配副本时保留安装记录和数据，先确认原版本与程序来源。不要手动修改摘要或合并两份笔记。

### 界面语言

**墨页**（简体中文） · **LeafNote**（英语） · **リーフノート**（日语）

安装向导和应用默认跟随系统显示语言，识别中文、英文、日文及其地区变体，其他语言默认显示简体中文。向导跟随系统明暗，点击步骤标题右侧带文字的语言菜单即可切换语言。主窗口和便签的语言图标位于标题栏右侧。也可在「设置 → 通用 → 界面语言」切换。已打开的主窗口和便签会一起更新。系统文件选择器和授权框使用操作系统的语言。

切换语言保留文件名、Markdown 正文、自定义名称和许可原文。`.md`、`.markdown`、`.mdown`、`.mkd` 和 `.txt` 等扩展名保持原样，默认打开程序也保持不变。

### 登录启动与文件关联

安装向导和「设置 → 通用」都提供 **关闭 / 常规 / 高优先级**，默认关闭。向导保存的选择会在应用中显示。Windows 高优先级使用当前用户的登录触发任务，启动约两秒后恢复普通进程优先级。macOS 使用用户 LaunchAgent 的 Standard 或 Interactive 类型。实际顺序由系统安排。

在「设置 → 文件关联」按后缀勾选并保存。「全选 Markdown」会选中 `.md`、`.markdown`、`.mdown`、`.mkd`，纯文本 `.txt` 单独选择。文件关联只决定双击时打开哪个程序，文件名、扩展名和内容都不会改变。勾选反映系统当前默认程序，待保存的更改会单独标明。Windows 对未指定默认程序的后缀会先尝试直接关联。已有默认应用且系统要求确认时，墨页打开[系统默认应用页面](https://learn.microsoft.com/en-us/windows/apps/develop/windows-integration/default-apps-platform)，返回后自动复核。macOS 将同一文稿类型的后缀合并，使用 [NSWorkspace](https://developer.apple.com/documentation/appkit/nsworkspace/setdefaultapplication%28at%3Atoopen%3Acompletion%3A%29) 申请更改，并按系统提示确认。

## 文件与拖拽

主窗口左侧和便签的「打开现有」共用文件列表。便签会临时切换整个页面，点「返回便签」或按 Esc 回到原文。支持打开 UTF-8 编码的 `.md`、`.markdown`、`.mdown`、`.mkd` 和 `.txt`。选择已有目录时文件留在原位置。

- **浏览**　单击进入文件夹，点顶部文件夹名称返回上一级。右键可新建、重命名、复制路径、打开所在位置或删除。拖动主窗口侧栏边缘调整宽度，双击边缘恢复默认宽度。
- **布局**　使用排序旁的两个图标在「详细列表」和「平铺」之间切换。平铺按宽度自动换列。两种布局都只绘制可见行，滚动条可直接拖到任意位置。
- **排序**　按修改时间、文件类型、文件大小或名称排列。选择「自定义」后，列表按上下边缘插入，平铺按左右边缘插入。每个笔记库分别记住排序方式，各文件夹保留自己的顺序。搜索结果不参与手动排序。
- **移动和复制**　各种排序下都可以拖到文件夹中央，或拖到顶部的上级目录入口。默认移动，Windows 按 Ctrl、[macOS 按 Option](https://support.apple.com/zh-cn/guide/mac-help/mh35852/mac) 拖动可复制。以松开鼠标时的按键为准。移动遇到同名项会停止，复制则生成带「副本」和编号的名称。布局、排序、默认动作、修饰键和拖动排序开关都在「设置 → 文件与拖拽」。
- **搜索**　先按整个库中的笔记名和相对路径匹配。点搜索框内右侧按钮同时查正文，首次启用会在后台建立索引。切回文件名搜索可释放正文索引和监听。按 Enter 打开首个结果。「设置 → 数据与索引」可手动重建索引。

移动会更新已打开笔记及便签的路径。复制读取已保存的内容，请先保存。单独移动笔记或图片不会改写 Markdown 中的相对链接，需要一起迁移时请移动包含笔记和附件的文件夹。复制目录遇到链接或特殊文件时会停止。

**永久删除不经过回收站。** 确认删除文件夹会移除其内部全部项目，包括非笔记文件。删除单篇笔记时，墨页只附带清理同级 `assets` 中由应用粘贴生成、摘要匹配且确实被该笔记引用的专用图片。其他库内笔记或打开的文档仍在引用时会保留。未打开的库外引用无法检测，请先备份。

## 写作

| 模式 | 用法 |
| --- | --- |
| 编辑 | 直接修改 Markdown 源码，保留标记 |
| 实时预览 | 在排版结果上输入，光标进入语法区域时展开标记，离开后收起 |
| 预览 | 只读浏览、选择复制、点击链接和查看图片 |

主窗口可以打开多个页签。切换页签时按需加载，已保存的后台页签会释放编辑器并保留位置。自动保存默认开启，停止输入约 900 毫秒后写回原文件。检测到外部修改时保留编辑内容，请先另存副本再重新载入。

基础语法包括标题、粗体、斜体、删除线、高亮、行内代码、围栏代码、链接、列表、任务、引用、分隔线、表格、图片和提示块。无序列表、有序列表、任务及提示块可混合嵌套，见[组合示例](docs/nesting.md)。

- 实时预览中点任务左边的方框直接勾选或取消，保持光标和滚动位置，支持撤销。Enter 延续列表，空项上再按一次退出。Shift + Enter 软换行，Tab 和 Shift + Tab 调整缩进。
- 提示块保留首行 `> [!TIP] 标题` 中的类型。双击 `TIP` 改为 `WARNING` 会即时变色，也可以右键更改类型。只读预览隐藏标记。「设置 → 提示块」可新增类型，分别配置两种明暗模式的配色。
- 点击图片或工具栏的画廊图标查看当前笔记的全部图片。底部缩略图和方向键可切换，支持滚轮缩放、拖动、旋转、复位和打开原图位置。支持 PNG、JPEG、WebP、GIF 首帧、BMP 和受限 SVG。默认关闭网络图片，可在「设置 → 通用」启用。
- 长文按约 96 KiB 分段，滑块对应全文，拖动时读取目标段。跨段前需要保存当前修改。写回时保留未载入的前后内容、BOM 和换行。字数、全选和撤销限于当前段。跨段会接续代码围栏和引用，其他跨段复杂语法、数学公式、流程图与任意 HTML 暂无完整渲染支持。

### 快捷键

在「设置 → 快捷键」搜索、录制、检测、清除或重置。冲突时保留原绑定。检测范围限于应用内。macOS 下将表中的 Ctrl 换为 Cmd、Alt 换为 Option，拖动修饰键在「文件与拖拽」单独配置。

| 操作 | Windows 默认键 |
| --- | --- |
| 新建笔记 / 打开文件 / 打开文件夹 | Ctrl + N / Ctrl + O / Ctrl + Shift + O |
| 新建文件夹 / 返回上一级 / 重命名 | Ctrl + Alt + N / Alt + ↑ / F2 |
| 搜索笔记 / 文内查找 | Ctrl + P / Ctrl + F |
| 编辑 / 实时预览 / 预览 | Ctrl + 1 / 2 / 3 |
| 展开收起侧栏 / 切换列表与平铺 | Ctrl + Shift + B / E |
| 新建便签 / 浮出当前笔记 | Ctrl + Shift + N / M |
| 当前便签置顶 / 切换明暗 | Ctrl + Shift + P / L |
| 插入图片 / 打开画廊 | Ctrl + Shift + I / G |
| 设置 | Ctrl + , |

## 便签与主题

在 Windows 上，主窗口左上角依次显示图标、当前语言的应用名和「新建便签」按钮。打开设置时也能点这个按钮，拖动标题栏中间的空白即可移动窗口。macOS 保留左侧红黄绿按钮，图标和名称居中。独立便签的文档名居中，左侧可以返回主窗口或切换置顶。

每张便签打开时默认置顶。点图钉只改变当前便签。靠近屏幕工作区左侧、顶部或右侧并移开指针，便签会收成与正文同底色的短条。贴屏幕的一侧为直角，中央短线沿用图标色。悬停或点击展开，拖回屏幕中间解除贴边。系统开启减少动态效果时直接切换。

- 「设置 → 通用」可关闭贴边，调整边条长度 40–200、厚度 8–24 个逻辑像素，默认 68 × 14。按住 Shift 以 5 为步长调整。
- 「设置 → 主题配色」默认同步主窗口和便签的明暗模式，可跟随系统。两种窗口的颜色和排版可独立设置、相互复制或联动。预设覆盖经典、莫奈、Catppuccin，代码块、行内代码和提示块各有独立配色。
- 选择 17 组预设中的一组，或新建配色。用一个主色生成浅色和暗色主题，调整色调、反转色相或对比度时可以预览效果。编辑器支持 HEX、HSB 和 RGB。保存后可用 JSON 导入、导出配色。
- 「设置 → 文字与间距」可调字号、行距、段间距，以及正文、提示块和行内代码四边的内边距。可联调或逐边修改。

![主题配色预设与主窗口和便签的外观联动](docs/theme.png)

| 暗色便签 | 便签里的「打开现有」 |
| --- | --- |
| ![暗色便签和底部状态栏](docs/sticky-dark.png) | ![文件浏览与排序菜单](docs/sticky-sort.png) |

## 数据与迁移

在 **设置 → 数据与索引** 中，两个位置各有独立的「更改」、复制路径和打开文件夹按钮。

- **当前笔记库**直接切换到选中的文件夹。已有笔记和附件仍在原处，已打开的文档可以继续编辑。
- **应用数据与设置**选择一个父文件夹并确认。墨页把当前设置写入其中空的或尚不存在的 `LeafNote Data`，保持当前笔记库不变。后续缓存和日志写入新位置，旧设置、旧索引和旧日志保留。若目标已被占用，切换会中止。
- 原始数据目录的 `profile-location.json` 记录新位置。请保留原始目录和其中的 `Notes`。目标盘离线时，先恢复连接再启动。外部数据位置使用绝对路径，复制便携程序时也要备份它。

| 运行方式 | 默认数据位置 |
| --- | --- |
| Windows 安装版 | `%LOCALAPPDATA%\leafnote\LeafNote\data` |
| macOS 安装版 | `~/Library/Application Support/dev.leafnote.LeafNote` |
| 自选数据父目录 | 该目录下的 `LeafNote Data` |
| 便携版 | 程序或 `.app` 旁的 `data` |
| 调试 | 仓库下的 `local/dev-data`，也可指定环境变量 `LEAFNOTE_DATA` 为独立绝对路径 |

1. 先确认笔记库和应用数据的实际路径，另备份外部笔记库和图片。若要更换程序路径，先关闭旧程序的登录启动，处理已有文件关联。
2. 保存并退出所有窗口。在新设备上准备对应架构的程序。未重定向的便携版可整体复制 `LeafNote`。其余情况分别备份原始目录的 `Notes/` 和当前设置目录的 `settings.json`，再复制到新设备的空数据目录。跨设备时不要沿用指向旧磁盘的定位文件。
3. 在新位置抽查笔记、附件和排序。外部目录变更后重新打开该文件夹，必要时重建索引，再设置登录启动和文件关联。确认备份可用后再清理旧目录。

## 构建与测试

[开发启动](scripts/dev.ps1) · [构建指南](docs/build.md) · [打包入口](scripts/package/all.ps1) · [验包](scripts/package/verify-release.ps1) · [维护规范](AGENTS.md) · [源码地图](sourcemap/INDEX.md)

只想体验墨页时，解压对应架构的便携包，双击其中的应用即可。开发时在项目根目录打开 PowerShell，使用 [dev.ps1](scripts/dev.ps1)（支持 Windows PowerShell 5.1 和 PowerShell 7）。

| 用途 | 命令 |
| --- | --- |
| 打开已有程序，跳过编译 | `.\scripts\dev.ps1` |
| 直接打开便签 | `.\scripts\dev.ps1 -Sticky` |
| 首次从源码启动或查看改动 | `.\scripts\dev.ps1 -Build` |

快速启动不会检查源码变化。修改代码后先退出已打开的开发窗口，再用 `-Build`。保留 `target/debug` 可以复用编译结果。开发数据默认放在 `local/dev-data`，与便携版分开。

使用 Rust 2024 edition 和锁定的依赖。Windows 需要 MSVC C++ 工具链、相应架构的库和 Windows SDK，Mac 原生构建需 Xcode。打包和资源校验用 Node.js 标准库。打包和验收脚本使用 PowerShell 7.4 及以上。以下命令从项目根目录运行。

```powershell
$env:CARGO_BUILD_JOBS = "4"
./scripts/dev.ps1 -Build
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
node scripts/check/locales.mjs
node scripts/check/docs.mjs
node scripts/package/notices.mjs --check
node sourcemap/map.mjs check
```

用 `node sourcemap/map.mjs 便签 置顶` 查询源码与测试。调试版可运行 `cargo run --locked --features qa -- --snapshots` 或 `--snap-setup`，生成的本地检查画面放在 `target/qa/`。可用 `LEAFNOTE_TEST_MARKDOWN` 指向混合语法测试样本的副本。

各平台的准备工作、单架构构建、向导与便携版打包、源码归档和运行验证见[多平台打包说明](docs/build.md)。

## 许可

墨页自身的源码、安装向导和配套脚本采用 [GNU GPL 第 3 版](LICENSE)（`GPL-3.0-only`）。分发二进制版本时请同时提供对应源码或按许可规定提供获取方式。字体、图标和第三方依赖分别适用各自的许可，均可在「设置 → 关于墨页」查看或导出。

### 霞鹜文楷

应用、便签、安装和卸载界面使用 [LXGW WenKai Regular v1.530](https://github.com/lxgw/LxgwWenKai/releases/tag/v1.530)。版权及保留字体名称见随附的 [SIL Open Font License 1.1 全文](assets/OFL.txt) 和 [上游文件](https://github.com/lxgw/LxgwWenKai/blob/v1.530/OFL.txt)。

`assets/LXGWWenKai-Regular.packed.br` 保存完整的 Regular 字体。构建资源时先按字形分组，再用 Brotli 压缩。封面字形也取自该字体。启动时在进程内还原原始字节，不注册系统字体。解压后的 SHA-256 为 `2d73eea94ad808999d90c0000c239a84a33b09d4bc6ab6c5b8bbf1eda8a7fc8b`。运行 `node scripts/package/font.mjs` 可以校验。三种语言的界面文字均由这一个字体覆盖。笔记中的特殊字符或表情可能由系统字体补充，部分日文汉字采用字库的通用字形。

### 图标与依赖

- GPUI 组件库采用的 Lucide 图标包含 [ISC 与 MIT 声明](assets/LICENSE-LUCIDE)。
- `assets/THIRD-PARTY.txt.br` 保存项目许可及 Windows x64、ARM64、x86 和 macOS arm64、x86_64 五个目标的依赖名称、版本、许可标识和去重的许可文本，包含字体和图标声明。源码目录中可用 `node scripts/package/notices.mjs --print` 读取。
- [生成脚本](scripts/package/notices.mjs) 从 `Cargo.lock` 对应的常规依赖图和发布包中提取声明。列表也可能包含编译时的宏和最终被链接器移除的模块。缺少独立声明文件时采用发布元数据和 [补充许可文本](assets/notices/)，包括 [Taffy](https://github.com/DioxusLabs/taffy/blob/d0ab9cf7344d702d2d24774d31e5237bde989c14/LICENSE)、[objc2](https://github.com/madsmtm/objc2/blob/d7d2fa23ceaa5e6096c923b081040e5d81b3b9df/LICENSE.md)、Rust Alloc、Rust i18n 和 Apache License 2.0。
- 打包工具只用于开发机。交叉构建所需的链接描述及来源校验值见 [mac-imports.json](scripts/lib/mac-imports.json)。应用包不附带 macOS 系统框架。
