//! Preserve semantic messages while a conflict, dialog, or image error is
//! visible. Do not bake the language used by a background worker into the UI.
use super::{tf, tr};
use std::{fmt, io::ErrorKind};

#[derive(Clone, Debug)]
pub enum Message {
    Text(&'static str),
    Value(&'static str, String),
    Detail(&'static str, Box<Message>),
}

impl Message {
    pub fn new(key: &'static str) -> Self {
        Self::Text(key)
    }

    pub fn value(key: &'static str, value: impl ToString) -> Self {
        Self::Value(key, value.to_string())
    }

    pub fn context(self, key: &'static str) -> Self {
        Self::Detail(key, Box::new(self))
    }

    pub fn from_error(error: &anyhow::Error) -> Self {
        if let Some(message) = error.downcast_ref::<Self>() {
            return message.clone();
        }
        if let Some(error) = error.downcast_ref::<std::io::Error>() {
            return Self::from_io(error);
        }
        // Some static library errors arrive through anyhow's string wrapper.
        // Only recognize complete catalog entries. No substring replacement.
        if let Some(text) = error.downcast_ref::<&'static str>()
            && let Some(row) = super::MESSAGES.iter().find(|row| row.contains(text))
        {
            return Self::new(row[0]);
        }
        Self::new("操作未完成，请重试")
    }

    pub fn from_io(error: &std::io::Error) -> Self {
        Self::new(match error.kind() {
            ErrorKind::NotFound => "文件或目录不存在",
            ErrorKind::PermissionDenied => "没有访问权限，请检查文件或目录的权限",
            ErrorKind::AlreadyExists => "已存在同名文件或文件夹",
            ErrorKind::StorageFull => "磁盘空间不足，请清理后重试",
            ErrorKind::ReadOnlyFilesystem => "存储位置只读，请选择其他位置",
            ErrorKind::InvalidData | ErrorKind::UnexpectedEof => "文件内容不完整或格式无效",
            ErrorKind::TimedOut => "操作超时，请重试",
            _ => {
                if let Some(code) = error.raw_os_error() {
                    return Self::value("系统无法完成此操作（错误代码 {0}）", code);
                }
                "操作未完成，请重试"
            }
        })
    }
}

impl fmt::Display for Message {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(key) => out.write_str(tr(key)),
            Self::Value(key, value) => out.write_str(&tf(key, &[value])),
            Self::Detail(key, message) => out.write_str(&tf(key, &[message])),
        }
    }
}

impl std::error::Error for Message {}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;

    #[test]
    fn diagnostics_keep_the_localized_context_and_leave_paths_verbatim() {
        let invalid = std::io::Error::new(ErrorKind::InvalidData, "technical cause");
        let path = r"D:\my {0} \日本語.md";
        let e = Err::<(), _>(invalid)
            .context(Message::value("无法读取 {0}", path))
            .unwrap_err();
        let problem = Message::from_error(&e);
        assert_eq!(problem.to_string(), format!("无法读取 {path}"));
        assert!(format!("{e:#}").contains("technical cause"));
        let denied = std::io::Error::from(ErrorKind::PermissionDenied);
        assert!(
            Message::from_error(&denied.into())
                .to_string()
                .contains("权限")
        );
        assert_eq!(
            Message::from_error(&anyhow::anyhow!(tr("文件或目录不存在"))).to_string(),
            "文件或目录不存在"
        );
    }
}
