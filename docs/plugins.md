# 墨页插件中心

[离线目录](../plugins/catalog.tsv) · [校验脚本](../scripts/check/plugins.mjs) · [构建](build.md) · [许可证](../LICENSE)

![墨页插件中心的笔记模板](plugins.png)

## 在应用内使用

打开「设置 → 插件中心」。第一次打开就能浏览随包提供的 Markdown 模板。按作者、名称、说明或标识搜索，打开「详情」预览，点「订阅」将选中的版本保存到本机。在「已安装」启用它，再点「用模板新建」。

新建时才展开日期与时间。生成的笔记可以照常编辑，后续更新或移除模板不会改动已有笔记。

* 「刷新目录」读取产品的公开清单。需要更新时点「更新」，启用状态随订阅保留。
* 「导入目录」选择一个本地 TSV 文件。它会替换当前浏览的列表。已安装内容单独保存，刷新失败时保留上一次有效列表。
* 本地文件和公开目录分开识别。相同 ID 只能从同类来源、相同作者和类型升级。试作时可用独立 ID。确需切换来源时，先卸载旧订阅再重新订阅。
* 无需注册账号。搜索、订阅和启用由本机完成。作者字段是展示文本，使用前请查看内容并核实来源。

## 制作第一个插件

在仓库根目录使用 Node.js。示例适用于支持 UTF-8 输出重定向的终端，例如 Bash 或 PowerShell 7.4。

```sh
node scripts/check/plugins.mjs --example studio.review > demo.tsv
node scripts/check/plugins.mjs demo.tsv
```

修改第二行，保留首行列名和字段间真实的制表符。文件使用无 BOM 的 UTF-8，以 LF 或 CRLF 换行。每份文件 1 到 64 条记录，最大 128 KiB。所有字段必填，首尾不能有空白，字段内不可含控制字符。应用会整体拒绝格式错误的清单。

| 字段 | 约定 |
| --- | --- |
| `id` | 唯一且长期不变，如 `studio.review`。最多 64 字符，以点分隔成至少两段，每段使用小写英文字母、数字或短横线 |
| `version` | 1 到 2147483647 的十进制整数，无前导零。每次修改递增 |
| `author` | 作者或团队名，最多 40 个 UTF-16 码元。发布后保持一致 |
| `name` | 名称，最多 48 个 UTF-16 码元 |
| `description` | 一句话说明用途，最多 160 个 UTF-16 码元 |
| `kind` | 固定为 `template` |
| `content` | 一行内容，最多 8192 个 UTF-8 字节 |

内容为 Markdown，使用字面量 `\n` 表示换行，使用 `{{date}}` 和 `{{time}}` 插入本地日期（年-月-日）和 24 小时制时间（时、分）。请勿加入 HTML 或图片，字段禁止 ASCII 感叹号和左尖括号。

作品使用应用提供的固定功能。清单不加载脚本、可执行程序或远程资源。要增加新类型，需要先在宿主中实现数据校验、预览、应用操作和测试，再提交目录记录。

## 本地验收与投稿

1. 导入 `demo.tsv`，检查搜索和预览，订阅后先确认默认停用。启用并使用一次，再停用，检查已创建的内容。
2. 把原文件保留为 `previous.tsv`，修改作品并提高版本，运行 `node scripts/check/plugins.mjs demo.tsv previous.tsv`。重新导入并测试更新与卸载。
3. 在 [leafnote-desktop](https://github.com/lyidle/leafnote-desktop) 提交合并请求，将自己的记录追加到[发布目录](../plugins/catalog.tsv)。保留其他条目，说明内容、来源和授权，附上预览与验证结果。运行 `node scripts/check/plugins.mjs` 校验合并后的完整文件。
4. 维护者审核合并到 `main` 后，电脑和手机都可以手动刷新目录。发版时同步手机仓的离线副本。测试数据和个人笔记、音频不随投稿提交。

## 实现位置

[校验与订阅](../src/domain/plugins/registry.rs) · [目录加载](../src/domain/plugins/source.rs) · [应用操作](../src/domain/plugins/action.rs) · [GPUI 页面](../src/ui/settings/plugins.rs) · [ArkUI 页面](../harmony/entry/src/main/ets/pages/Plugins.ets)

## 切换目录与同名作品

从本地或社区目录切回内置目录时，选择「恢复内置目录」。切换目录不会删除订阅。遇到编号相同、作者或来源不同的作品时，先到「已安装」核对旧版，确认需要切换后再卸载并重新订阅。
