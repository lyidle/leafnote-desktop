# 墨页开发入口

本目录是采用 [GNU GPL 第 3 版](LICENSE)（`GPL-3.0-only`）的独立 Rust 应用。关于页与离线声明见[许可说明](README.md#许可)。传统桌面打包目标为 Windows x64、ARM64、x86，macOS arm64、x86_64 和 Linux amd64、arm64。鸿蒙电脑使用 ArkUI 和独立 Rust 核心。Windows 10 22H2 与 11 共用同一架构产物。平台范围、用户说明和构建步骤见 [README.md](README.md)。功能、源码和测试的对应关系见[源码地图](sourcemap/INDEX.md)，运行 `node sourcemap/map.mjs check` 可校验地图。上级工作区的授权与路径约定仍适用。没有提交、推送、发布、替用户启用登录项或操作其真实笔记库的默认授权。

## Git 提交

- 这个独立仓库采用英文 Conventional Commits，覆盖上级工作区的中文标题格式。提交、推送仍需分别取得授权。
- 使用 `type(scope): verb + object`，`scope` 可选，填写实际模块。类型可用 `feat`、`fix`、`docs`、`style`、`refactor`、`perf`、`test`、`build`、`ci`、`chore`、`revert`。不兼容变更可在冒号前加 `!`。
- 标题不超过 72 个字符。英文描述以小写动词原形开头，点明行为和对象，末尾不加句号。禁止 `update code`、`fix bug`、`stage code changes` 等泛化标题。示例为 `feat(editor): add Markdown editing and desktop sticky notes`。
- 正文用英文，和标题间隔一行，说明原因、影响或取舍。关联问题和破坏性变更放在页脚，如 `Fixes #123` 或 `BREAKING CHANGE: ...`。提交前结合实际差异复核表述。
- Git 克隆后在本仓执行 `git config --local core.hooksPath .githooks` 启用 `commit-msg` 检查。用 `node .githooks/commit-msg --self-test` 验证格式和常见占位标题规则。

## 开发预览与打包

- 在仓库根目录运行 [`.\scripts\dev.ps1`](scripts/dev.ps1)。无参数打开开发菜单，选择 `dev` 编译并启动日常开发版。手动 `dev` 和 `sandbox` 在当前桌面开窗，沙盒仅隔离数据。Windows 自动验收用 `windows-qa` 和 `windows-release-qa`，在独立桌面执行，隔离失败即停止。Linux 用 `linux-qa` 在虚拟显示器中验收。详见[命令和目录](docs/build.md#开发菜单与隔离验收)。打包完成后，用这个入口复查启动，并用 `-Sticky` 检查便签。
- `scripts/package/` 下的 `all.ps1`、`windows.ps1` 和 `macos.ps1` 每批打包前清空本仓的 `dist/` 和 `local/dev-data/`，目录内的测试笔记和设置一并清除。多架构用 `all.ps1` 一次构建，成品直接放在 `dist/`。仅归档源码或验包不清理。遇到占用或链接应停止，不跟随配置指向的外部目录，不动安装实例。

## 代码入口

| 位置 | 职责 |
| --- | --- |
| `src/main.rs`、`src/packed.rs`、`src/packed/` | 启动参数、单实例入口、内嵌资源读取 |
| [`locales/`](locales/)、`src/i18n/` | 多语言词表、系统语言与显示消息。生成、字体覆盖及安装向导的检查见[增加界面语言](docs/build.md#增加界面语言) |
| `src/domain/` | 设置序列化和校验、快捷键、配色库与单个主色派生的亮暗主题。`color.rs` 处理 HSB 和调色参数，`presets.rs` 管理预设与自定义方案 |
| `src/markdown/` | 块级扫描、行内区间、增量编辑、撤销、图片引用、输入规则。`quotes.rs` 处理嵌套引用、提示块和跨段接续 |
| `src/storage/` | UTF-8 分段读写、换行保真、文件管理、正文搜索、索引、文件事件和跨进程打开请求。`location.rs` 处理应用数据位置、原始目录与独立笔记库 |
| `src/ui/session.rs`、`workspace.rs` | 共用笔记实体、异步存取、窗口与页签生命周期 |
| `src/ui/chrome.rs`、`src/ui/workspace.rs`、`src/ui/workspace/bars.rs` | 主窗口和向导提供语言菜单，便签仅跟随语言变化并保留明暗切换。文件与文件夹选择交给系统。工作区含页签、编辑工具栏、查找和状态栏，布局测试在 `src/ui/tests/bars.rs` |
| `src/ui/editor/` | 编辑、实时预览、只读预览的原生排版、命中、输入法和选择。`embeds.rs` 处理一行内多张图，`scroll.rs` 管理全文滑块与跨段读取，`callouts.rs` 处理提示块类型选择，`caret.rs` 处理光标闪烁和可见性 |
| `src/ui/images.rs`、`src/ui/images/`、`gallery.rs` | 图片加载预算、解码、缩略图和画廊 |
| `src/ui/sidebar/`、`src/ui/session/transfer.rs`、`src/storage/manage/` | 两窗共用文件列表与平铺、排序和拖拽、移动后同步编辑状态、后台复制与重命名。操作测试在 `src/ui/tests/library/` |
| `src/ui/settings/`、`style.rs`、`reveal.rs` | 配置面板、窗口主题与切换动画 |
| `src/platform/`、`src/ui/docking.rs` | 置顶、屏幕工作区和边条形状、贴边触发、定位文件、登录启动和第三方声明。`src/ui/docking/grip.rs` 统一绘制收起、过渡和设置预览中的边条，`src/ui/qa/edges.rs` 在隐藏窗口核对底色和短线 |
| `src/platform/associations/`、`src/ui/settings/associations.rs` | 系统默认程序检测、保存、返回窗口时复核及候选项清理，详见[文件关联](README.md#登录启动与文件关联) |
| `src/installer/`、`build.rs` | 安装与卸载向导、落盘与回滚、引导程序和图标资源。`integration.rs` 处理目标程序的笔记库、语言、登录启动与关联选项，`mac_entry.rs` 是 macOS 向导入口 |
| [scripts/dev.ps1](scripts/dev.ps1) | 无参数打开菜单，选择开发版或隔离验收。`-Sticky` 打开便签，`-WhatIf` 预览计划。默认使用 `local/dev-data` |
| [scripts/package/](scripts/package/)、[scripts/check/](scripts/check/)、[scripts/lib/](scripts/lib/) | 打包与产物校验、运行检查与测量、共用工具，见[脚本目录](docs/build.md#脚本目录) |

## 维护要点

- 保持原生 GPUI。主程序、便签和向导共用组件和字体。保留 `gpui-kit` 的 `test-support` 特性，主题动画依赖它开放的窗口内存帧接口。`qa` 只用于调试构建的示例场景。
- 主窗口和便签共享一个 `Session`。同一文件的修改、冲突和删除状态要在所有窗口一致。同步明暗由 `Settings::set_mode` 和 `set_sync_mode` 处理，样式联动独立。仅主动切换的窗口可读取当前图像，其他可见窗口使用短淡入，收起时只改边条色。
- 置顶和停靠属于单个便签，开窗默认置顶。贴边按各显示器可用区域计算，Windows 使用客户区物理像素，macOS 使用 AppKit 点。保持边条靠屏幕的两个角为直角、朝桌面的两个角为圆角。边条默认长 68、厚 14，范围由 `GripSize` 统一定义。只在收放时请求动画帧，尊重系统减少动画设置。不要引入常驻全局鼠标钩子或定时轮询。
- 快捷键统一在 `domain/shortcuts.rs` 定义，命令进入 `ui/shortcuts.rs` 分发。检查可录制、可检测冲突、可清除、可恢复默认值以及输入法组合状态。目前按首版开发，直接维护一套代码和配置结构，不写旧版兼容分支。首次启动用默认值，校验当前字段范围，保留读取失败的原文件。
- 文本位置在缓冲区内使用 UTF-8 字节，系统输入法使用 UTF-16，移动和删除尊重字素边界。调整 Markdown 时一并检查源码到显示区间的映射、中文输入、表情、软换行、撤销以及增量结果与整段解析的一致性。
- 长文滑块拖动期间应实时定位。当前分段按行高滚动，跨段读取复用已访问的边界，只让最新目标等候。检查尚未松手时的正文、文件列表位置及保存保护。实时预览中保留可编辑的提示块类型，跨行底色和竖线连续绘制。点击任务框保持选择和滚动位置。
- 在后台执行目录遍历、文件和图片读取。过期结果不得覆盖后续请求。保留按需加载与内存预算，避免固定周期刷新界面。正文索引是可重建的候选过滤器，命中需要核对原文。
- 便签独立运行时保持笔记库未扫描。侧栏、正文索引、监听器、查找和设置控件各自按使用时机初始化。关闭主窗口后让便签保留正在编辑的内容并释放文件列表。图片请求在全应用共享解码资源，编辑视图只持有所需的像素。行可见时仍要逐图判断裁剪范围，正文图、缩略图和查看器按用途区分。验证滚动后画廊选中位置和缓存释放。
- 整篇文档的磁盘偏移和跨页图片位置使用 `u64`，页内字节位置使用 `usize`。在 32 位目标上也要检查长度、加法和转换。安装向导及程序内架构标识均来自编译目标。
- 保存前重新核对磁盘版本，保留未加载部分、BOM 和换行。删除检查真实路径、重定向、未保存状态、附件归属和引用。只用临时夹具验证破坏性操作。迁移边界见 [数据与迁移](README.md#数据与迁移)。
- 构建副产物置于 `target/`，分发件置于 `dist/`，调试数据置于 `local/`。不要打包开发数据、密钥或本机路径。依赖、字体或资源变化时更新来源和第三方声明。
- Windows 发行流程使用 `packed-setup` 和 `scripts/package/windows.ps1`。完整程序写入 `target/<Rust 目标>/package/`。程序字体和安装数据按 PE 节表定位，修改资源格式时同步 `src/ui/font.rs`、`src/installer/bootstrap.rs` 及 `scripts/lib/windows-*.mjs`，验证完好包和受损副本。
- 验收时记录实际执行的平台、版本和样本条件。交叉构建检查与实机验收分开记录。先看叶子仓 `git status --short --branch`，保留已有改动，完成后做差异检查。需要实际构建、测试或发布时按用户授权范围执行。

## 账号与备份

- 墨页当前无登录凭据。偏好与索引保存在 `leafnote.db`，笔记正文和附件保留为 Markdown 与资源文件。普通设置、笔记和附件导出不要求文件密码。
- 后续增加登录功能时，由应用管理本机随机密钥，将账号密码加密写入实例 SQLite。禁止依赖系统凭据库或在普通配置、索引、日志、历史和分发包中保存凭据。密码默认遮挡，用户点击眼睛后可查看，切换窗口时恢复遮挡。
- 含登录凭据的导出必须设置并确认至少 10 位文件密码。使用独立随机盐和随机数，通过 Argon2id 派生密钥并以 AES-256-GCM 加密整个文件。文件密码、会话和本机密钥都不随包导出。应用不保存文件密码，禁止写入日志或传给插件。
- 导入先用文件密码验密并校验内容，再用目标实例密钥重新加密并写入数据库。密码错误、内容损坏或用户取消时，原有配置和凭据保持不变。使用隔离实例和合成凭据验证跨实例恢复、错误密码、篡改与普通导出的排除范围。

## 性能维护

- 以同一机器、架构、发布配置和隔离样本对照改动前后。分别记录安装包、便携包、解包后应用文件和安装记录的字节数。复查重复资源、调试符号、未用依赖与压缩方式。保留完整字形、GPLv3 全文、字体和依赖许可，验证解压后摘要及离线导出。
- 对欢迎页、便签、长文、多标签、安装向导与多图窗口分别记录预热和观察时长、进程 CPU 时间、专用工作集、私有提交、显存和 GPU 引擎利用率。记录折叠与恢复后的状态。无可用计数器时写明缺测。复测明显回退，保留样本条件与原因，见[测量记录](docs/performance.md)。
- 动画仅在状态切换期间请求帧，窗口隐藏、动画结束或系统减少动态效果时立即停帧。空闲窗口按事件更新。检查多窗口缓存能否共享与按需释放，按显示尺寸及缩放裁剪图片，避免在绘制中重复读盘或解码。
- 构建任务控制并行度，默认最多四个 Cargo 作业。测量时避开本项目并发构建，使用 `target/` 内的临时数据和进程级环境变量。禁止通过清空工作集或修改系统设置制造低占用结果。

## 本机签名

签名材料与独立恢复包归当前项目的 `local/signing/`，只允许签名和备份工具在授权范围内使用。禁止提交、输出、随源码或安装包分发，禁止清理此目录。公开指纹与备份脚本在 `scripts/signing/`，操作说明见 [构建指南](docs/build.md)。

在新工作副本中运行 `git config --local core.hooksPath .githooks` 启用提交前检查。用 `node .githooks/pre-commit --self-test` 检查本机资料和密钥排除规则。
