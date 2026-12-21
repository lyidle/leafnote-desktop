//! One command catalog drives menus, hints, recording, validation and dispatch.
use crate::i18n::{tf, tr};
use anyhow::{Result, bail, ensure};
use gpui_kit::Keystroke;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

macro_rules! commands {
    ($($id:ident, $group:literal, $name:literal, $key:literal;)+) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Hash,Serialize,Deserialize)]
        pub enum Cmd { $($id,)+ }
        impl Cmd {
            pub const ALL: &'static [Self] = &[$(Self::$id,)+];
            pub fn label(self) -> &'static str { tr(match self { $(Self::$id => $name,)+ }) }
            pub fn group(self) -> &'static str { tr(match self { $(Self::$id => $group,)+ }) }
            fn original_key(self) -> &'static str { match self { $(Self::$id => $key,)+ } }
            pub fn default_key(self) -> &'static str {
                #[cfg(target_os="macos")]
                {
                    static KEYS: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| {
                        Cmd::ALL.iter().map(|&cmd| {
                            let key = cmd.original_key();
                            if cmd == Cmd::Redo { "Cmd + Shift + Z".into() }
                            else if cmd == Cmd::Replace { "Cmd + Option + F".into() }
                            else if cmd == Cmd::NewSticky { "Ctrl + Shift + Space".into() }
                            else if cmd.global() { key.to_owned() }
                            else if cmd == Cmd::DeleteItem { "Cmd + Backspace".into() }
                            else if matches!(cmd, Cmd::Next | Cmd::Previous) { key.to_owned() }
                            else { key.replace("Ctrl + ", "Cmd + ").replace("Alt + ", "Option + ") }
                        }).collect()
                    });
                    &KEYS[self as usize]
                }
                #[cfg(not(target_os="macos"))]
                self.original_key()
            }
        }
    }
}

commands! {
    NewSticky, "全局快捷键","新建便签","Ctrl + Space";
    ToggleMain, "全局快捷键","显示或隐藏主窗口","Ctrl + Shift + Z";
    ToggleStickies, "全局快捷键","显示或隐藏全部便签","Ctrl + Shift + A";
    New, "文件","新建笔记","Ctrl + N";
    Open, "文件","打开文件","Ctrl + O";
    ImportNotes, "文件","导入笔记文件","Ctrl + Alt + I";
    ImportFolder, "文件","导入整个文件夹","Ctrl + Alt + Shift + I";
    Folder, "文件","打开文件夹","Ctrl + Shift + O";
    Save, "文件","保存","Ctrl + S";
    SaveAs, "文件","另存副本","Ctrl + Shift + S";
    Rename, "文件","重命名","F2";
    Reload, "文件","重新载入","Ctrl + R";
    Close, "文件","关闭当前页签或便签","Ctrl + W";
    Float, "便签","在便签打开当前笔记","Ctrl + Shift + M";
    Pin, "便签","切换便签置顶","Ctrl + Shift + P";
    Main, "便签","显示主窗口","Ctrl + Shift + H";
    Search, "工作区","搜索笔记","Ctrl + P";
    FullSearch, "工作区","全库搜索","Ctrl + Shift + F";
    Find, "工作区","在文内查找","Ctrl + F";
    Replace, "工作区","查找和替换","Ctrl + H";
    FindNext, "工作区","下一处匹配","F3";
    FindPrev, "工作区","上一处匹配","Shift + F3";
    Sidebar, "工作区","展开或收起侧栏","Ctrl + Shift + B";
    Layout, "工作区","切换详细列表和平铺","Ctrl + Shift + E";
    Next, "工作区","下一个页签","Ctrl + Tab";
    Previous, "工作区","上一个页签","Ctrl + Shift + Tab";
    Refresh, "工作区","刷新文件列表","F5";
    NewFolder, "文件","新建文件夹","Ctrl + Alt + N";
    Parent, "工作区","返回上级目录","Alt + Up";
    ListUp, "工作区","文件列表上一行","Up";
    ListDown, "工作区","文件列表下一行","Down";
    ListLeft, "工作区","平铺上一项","Left";
    ListRight, "工作区","平铺下一项","Right";
    OpenItem, "工作区","打开选中项目","Enter";
    DeleteItem, "工作区","删除选中项目…","Delete";
    Reveal, "文件","打开所在位置","Ctrl + Alt + O";
    Gallery, "画廊","查看文中图片","Ctrl + Shift + G";
    EarlierImage, "画廊","上一张","Left";
    LaterImage, "画廊","下一张","Right";
    ZoomIn, "画廊","放大图片","=";
    ZoomOut, "画廊","缩小图片","-";
    Actual, "画廊","重置图片","0";
    Rotate, "画廊","顺时针旋转","R";
    Dismiss, "工作区","关闭浮层或返回笔记","Escape";
    Settings, "工作区","设置","Ctrl + ,";
    Theme, "工作区","切换明暗主题","Ctrl + Shift + L";
    Edit, "阅读","编辑","Ctrl + 1";
    Live, "阅读","实时预览","Ctrl + 2";
    Preview, "阅读","预览","Ctrl + 3";
    NextPage, "阅读","下一段长文","Alt + Right";
    PrevPage, "阅读","上一段长文","Alt + Left";
    Larger, "阅读","放大文字","Ctrl + =";
    Smaller, "阅读","缩小文字","Ctrl + -";
    ResetZoom, "阅读","还原字号","Ctrl + 0";
    Bold, "格式","加粗","Ctrl + B";
    Italic, "格式","斜体","Ctrl + I";
    Strike, "格式","删除线","Ctrl + Shift + X";
    Code, "格式","行内代码","Ctrl + E";
    Fence, "格式","代码块","Ctrl + Shift + K";
    Link, "格式","链接","Ctrl + K";
    InsertImage, "格式","插入本地图片","Ctrl + Shift + I";
    Heading1, "格式","一级标题","Ctrl + Alt + 1";
    Heading2, "格式","二级标题","Ctrl + Alt + 2";
    Heading3, "格式","三级标题","Ctrl + Alt + 3";
    Heading4, "格式","四级标题","Ctrl + Alt + 4";
    Heading5, "格式","五级标题","Ctrl + Alt + 5";
    Heading6, "格式","六级标题","Ctrl + Alt + 6";
    Bullets, "格式","无序列表","Ctrl + Shift + 8";
    Numbers, "格式","有序列表","Ctrl + Shift + 7";
    Task, "格式","任务清单","Ctrl + Enter";
    SoftBreak, "格式","插入行内换行","Shift + Enter";
    Indent, "格式","增加缩进","Tab";
    Outdent, "格式","减少缩进","Shift + Tab";
    Quote, "格式","引用","Ctrl + Shift + Q";
    Undo, "文本","撤销","Ctrl + Z";
    Redo, "文本","重做","Ctrl + Y";
    Copy, "文本","复制","Ctrl + C";
    Cut, "文本","剪切","Ctrl + X";
    Paste, "文本","粘贴","Ctrl + V";
    SelectAll, "文本","全选","Ctrl + A";
}
impl Cmd {
    pub fn global(self) -> bool {
        matches!(
            self,
            Self::NewSticky | Self::ToggleMain | Self::ToggleStickies
        )
    }
    pub fn plain_allowed(self, k: &Keystroke) -> bool {
        let m = k.modifiers;
        let tab = matches!(self, Self::Indent | Self::Outdent) && k.key == "tab";
        let soft = self == Self::SoftBreak && k.key == "enter" && m.shift;
        let list = self.list_only()
            && matches!(
                k.key.as_str(),
                "up" | "down" | "left" | "right" | "enter" | "delete"
            );
        (self == Self::Dismiss && k.key == "escape" && !m.modified())
            || ((self.image_only() || tab || soft || list) && !m.control && !m.platform && !m.alt)
    }
    pub fn list_only(self) -> bool {
        matches!(
            self,
            Self::ListUp
                | Self::ListDown
                | Self::ListLeft
                | Self::ListRight
                | Self::OpenItem
                | Self::DeleteItem
        )
    }
    pub fn image_only(self) -> bool {
        matches!(
            self,
            Self::EarlierImage
                | Self::LaterImage
                | Self::ZoomIn
                | Self::ZoomOut
                | Self::Actual
                | Self::Rotate
        )
    }
    pub fn block_prefix(self) -> Option<&'static str> {
        Some(match self {
            Self::Heading1 => "# ",
            Self::Heading2 => "## ",
            Self::Heading3 => "### ",
            Self::Heading4 => "#### ",
            Self::Heading5 => "##### ",
            Self::Heading6 => "###### ",
            Self::Bullets => "- ",
            Self::Numbers => "1. ",
            Self::Quote => "> ",
            Self::Task => "- [ ] ",
            _ => return None,
        })
    }
    pub fn wrapping(self) -> Option<(&'static str, &'static str, &'static str)> {
        Some(match self {
            Self::Bold => ("**", tr("粗体"), "**"),
            Self::Italic => ("*", tr("斜体"), "*"),
            Self::Strike => ("~~", tr("删除线"), "~~"),
            Self::Code => ("`", tr("代码"), "`"),
            Self::Fence => ("```\n", tr("代码"), "\n```"),
            Self::Link => ("[", tr("链接"), "](https://)"),
            _ => return None,
        })
    }
}

pub fn chord(k: &Keystroke) -> Option<String> {
    if k.key.is_empty() || k.is_modifier_key() {
        return None;
    }
    let m = k.modifiers;
    let mut result = String::with_capacity(24);
    for (on, word) in [
        (m.control, "Ctrl"),
        (
            m.platform,
            if cfg!(target_os = "macos") {
                "Cmd"
            } else {
                "Win"
            },
        ),
        (
            m.alt,
            if cfg!(target_os = "macos") {
                "Option"
            } else {
                "Alt"
            },
        ),
        (m.shift, "Shift"),
    ] {
        if on {
            result.push_str(word);
            result.push_str(" + ");
        }
    }
    let at = result.len();
    result.push_str(&k.key);
    result[at..].make_ascii_lowercase();
    if let Some(first) = result.get_mut(at..at + 1) {
        first.make_ascii_uppercase();
    }
    Some(result)
}

pub fn validate(key: &Keystroke) -> Result<String> {
    let k = chord(key).ok_or_else(|| anyhow::anyhow!("{}", tr("需要一个主键")))?;
    let m = key.modifiers;
    let function = key
        .key
        .strip_prefix('f')
        .and_then(|s| s.parse::<u8>().ok())
        .is_some_and(|n| (1..=24).contains(&n));
    ensure!(
        m.control || m.alt || m.platform || function,
        "{}",
        tr("请使用组合键或 F1–F24，避免影响正常输入")
    );
    ensure!(
        !matches!(
            k.as_str(),
            "Alt + F4"
                | "Alt + Tab"
                | "Ctrl + Alt + Delete"
                | "Cmd + Q"
                | "Cmd + Tab"
                | "Cmd + Space"
                | "Cmd + H"
                | "Win + L"
        ),
        "{}",
        tr("该组合由系统保留")
    );
    Ok(k)
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(transparent)]
pub struct Bindings(BTreeMap<Cmd, String>);
impl Bindings {
    // A missing entry inherits its default. Preserve explicit unbindings on disk.
    pub fn cleared() -> Self {
        Self(
            Cmd::ALL
                .iter()
                .copied()
                .map(|cmd| (cmd, String::new()))
                .collect(),
        )
    }
    pub fn key(&self, c: Cmd) -> &str {
        self.0
            .get(&c)
            .map(String::as_str)
            .unwrap_or_else(|| c.default_key())
    }
    // Gallery commands and directory navigation are never active together.
    // Global actions conflict with either scope, including user bindings.
    pub fn lookup(&self, key: &str, gallery: bool) -> Option<Cmd> {
        if key.is_empty() {
            return None;
        }
        Cmd::ALL.iter().copied().find(|&c| {
            (if gallery {
                !c.list_only()
            } else {
                !c.image_only()
            }) && self.key(c) == key
        })
    }
    fn conflict(&self, cmd: Cmd, key: &str) -> Option<Cmd> {
        if key.is_empty() {
            return None;
        }
        Cmd::ALL.iter().copied().find(|&c| {
            c != cmd
                && self.key(c) == key
                && !(c.image_only() && cmd.list_only() || c.list_only() && cmd.image_only())
        })
    }
    pub fn set(&mut self, cmd: Cmd, key: String) -> Result<()> {
        if let Some(other) = self.conflict(cmd, &key) {
            bail!("{}", tf("与「{0}」冲突，原快捷键已保留", &[&other.label()]))
        }
        if key == cmd.default_key() {
            self.0.remove(&cmd);
        } else {
            self.0.insert(cmd, key);
        }
        Ok(())
    }

    pub fn validate_all(&self) -> Result<()> {
        for &cmd in Cmd::ALL {
            let key = self.key(cmd);
            if key.is_empty() {
                continue;
            }
            self.check(cmd)?;
            if key == cmd.default_key() {
                continue;
            }
            let mut stroke = Keystroke::default();
            let mut parts = key.rsplit(" + ");
            let base = parts.next().unwrap_or("");
            ensure!(
                !base.is_empty() && base.len() <= 32 && !base.chars().any(char::is_whitespace),
                "{}",
                tr("快捷键格式无效")
            );
            stroke.key = base.to_ascii_lowercase();
            for p in parts {
                match p {
                    "Ctrl" => stroke.modifiers.control = true,
                    "Shift" => stroke.modifiers.shift = true,
                    "Cmd" | "Win" => stroke.modifiers.platform = true,
                    "Alt" | "Option" => stroke.modifiers.alt = true,
                    _ => bail!("{}", tr("快捷键格式无效")),
                }
            }
            ensure!(
                chord(&stroke).as_deref() == Some(key),
                "{}",
                tr("快捷键格式无效")
            );
            if !cmd.plain_allowed(&stroke) {
                validate(&stroke)?;
            }
        }
        Ok(())
    }
    pub fn check(&self, cmd: Cmd) -> Result<()> {
        let k = self.key(cmd);
        ensure!(!k.is_empty(), "{}", tr("未绑定快捷键"));
        ensure!(self.conflict(cmd, k).is_none(), "{}", tr("快捷键冲突"));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_all_survives_reload_and_restoring_one_keeps_the_rest_unbound() {
        let saved = serde_json::to_string(&Bindings::cleared()).unwrap();
        let cleared: Bindings = serde_json::from_str(&saved).unwrap();
        cleared.validate_all().unwrap();
        assert!(Cmd::ALL.iter().all(|&cmd| cleared.key(cmd).is_empty()));
        for global in [false, true] {
            let mut restored = cleared.clone();
            let cmd = Cmd::ALL
                .iter()
                .copied()
                .find(|c| c.global() == global && !c.default_key().is_empty())
                .unwrap();
            restored.set(cmd, cmd.default_key().to_owned()).unwrap();
            restored.validate_all().unwrap();
            for &c in Cmd::ALL {
                assert_eq!(restored.key(c), if cmd == c { c.default_key() } else { "" });
            }
        }
    }
    #[test]
    fn all_commands_reachable_without_ambiguity() {
        let mut b = Bindings::default();
        b.validate_all().unwrap();
        assert_ne!(b.key(Cmd::Redo), b.key(Cmd::ToggleMain));
        for c in Cmd::ALL {
            assert_eq!(b.lookup(b.key(*c), c.image_only()), Some(*c));
            assert!(b.check(*c).is_ok());
        }
        assert_eq!(b.lookup("Left", false), Some(Cmd::ListLeft));
        assert_eq!(b.lookup("Left", true), Some(Cmd::EarlierImage));
        assert!(b.set(Cmd::New, "Left".into()).is_err());
        assert!(b.set(Cmd::ListLeft, "Right".into()).is_err());
        assert!(b.set(Cmd::New, Cmd::Open.default_key().into()).is_err());
        assert!(b.set(Cmd::Open, String::new()).is_ok());
        assert!(b.check(Cmd::Open).is_err());
        assert!(b.set(Cmd::New, Cmd::Open.default_key().into()).is_ok());
        let copy: Bindings = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
        assert_eq!(copy, b);
        assert_eq!(copy.lookup("", false), None);
    }
    #[test]
    fn preserve_typing_and_system_controls() {
        for key in ["a", "shift-b", "enter", "alt-f4"] {
            assert!(validate(&Keystroke::parse(key).unwrap()).is_err());
        }
        assert_eq!(
            validate(&Keystroke::parse("ctrl-shift-z").unwrap()).unwrap(),
            "Ctrl + Shift + Z"
        );
        assert_eq!(validate(&Keystroke::parse("f12").unwrap()).unwrap(), "F12");
    }
}
