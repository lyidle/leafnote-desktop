//! Launch Services associates content types, so suffixes that resolve to the
//! same UTI share one choice and one system confirmation panel.
use super::*;
use anyhow::{Context, anyhow};
use block2::RcBlock;
use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSError, NSString, NSURL};
use objc2_uniform_type_identifiers::UTType;

const MARKDOWN: &str = "net.daringfireball.markdown";
const TEXT: &str = "public.plain-text";

fn bundle(exe: &Path) -> Result<&Path> {
    ensure!(
        exe.ends_with("Contents/MacOS/LeafNote"),
        crate::i18n::tr("请从 LeafNote.app 使用文件关联")
    );
    exe.ancestors()
        .nth(3)
        .context(crate::i18n::tr("无法定位墨页应用包"))
}

fn content_type(ext: &str) -> Result<Retained<UTType>> {
    if ext == "txt" {
        return UTType::typeWithIdentifier(&NSString::from_str(TEXT))
            .context(crate::i18n::tr("系统未识别纯文本类型"));
    }
    // Never broaden a Markdown-only request to all plain text. Prefer the
    // declared Markdown type to a dynamic extension-only identifier.
    if let Some(kind) = UTType::typeWithFilenameExtension(&NSString::from_str(ext))
        && !kind.isDynamic()
        && kind
            .identifier()
            .to_string()
            .to_ascii_lowercase()
            .contains("markdown")
    {
        return Ok(kind);
    }
    UTType::typeWithIdentifier(&NSString::from_str(MARKDOWN))
        .context(crate::i18n::tr("系统未识别 Markdown 类型"))
}

fn grouped(extensions: &[&'static str]) -> Result<Vec<Extensions>> {
    let mut groups: Vec<(String, Extensions)> = Vec::new();
    for ext in extensions {
        let id = content_type(ext)?.identifier().to_string();
        if let Some((_, list)) = groups.iter_mut().find(|(key, _)| *key == id) {
            list.push(ext);
        } else {
            groups.push((id, vec![ext]));
        }
    }
    Ok(groups.into_iter().map(|(_, list)| list).collect())
}

fn status(app: &Path, extensions: Extensions) -> Result<Status> {
    let kind = content_type(extensions[0])?;
    let path = NSWorkspace::sharedWorkspace()
        .URLForApplicationToOpenContentType(&kind)
        .and_then(|url| url.path())
        .map(|p| PathBuf::from(p.to_string()));
    let ours = path
        .as_ref()
        .is_some_and(|p| p == app || p.canonicalize().is_ok_and(|p| p == app));
    let current = path
        .as_ref()
        .and_then(|p| p.file_stem())
        .map(|s| s.to_string_lossy().into_owned());
    Ok(Status {
        extensions,
        current,
        ours,
    })
}

pub(super) fn inspect(exe: &Path) -> Result<Vec<Status>> {
    MainThreadMarker::new().context(crate::i18n::tr("请在主线程读取默认应用"))?;
    autoreleasepool(|_| {
        let app = bundle(exe)?;
        grouped(EXTENSIONS)?
            .into_iter()
            .map(|items| status(app, items))
            .collect()
    })
}

fn ask(app: &Path, ext: &str) -> Result<async_channel::Receiver<Result<()>>> {
    MainThreadMarker::new().context(crate::i18n::tr("请在主线程申请默认应用"))?;
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath_isDirectory(
            &NSString::from_str(app.to_str().context(crate::i18n::tr("应用路径无效"))?),
            true,
        );
        let kind = content_type(ext)?;
        let (tx, rx) = async_channel::bounded(1);
        let completion = RcBlock::new(move |error: *mut NSError| {
            // SAFETY: AppKit supplies a nullable NSError valid during this callback.
            let result = match unsafe { error.as_ref() } {
                Some(err) => Err(anyhow!("{}", err.localizedDescription())),
                None => Ok(()),
            };
            let _ = tx.try_send(result);
        });
        NSWorkspace::sharedWorkspace()
            .setDefaultApplicationAtURL_toOpenContentType_completionHandler(
                &url,
                &kind,
                Some(&completion),
            );
        Ok(rx)
    })
}

async fn set_default(app: &Path, group: Extensions) -> Result<()> {
    if autoreleasepool(|_| status(app, group.clone()))?.ours {
        return Ok(());
    }
    let name = label(&group);
    // Sequential dialogs. No Objective-C objects cross an await.
    ask(app, group[0])?
        .recv()
        .await
        .context(crate::i18n::tr("系统未返回结果"))?
        .with_context(|| crate::i18n::tf("未更改 {0} 的默认应用", &[&name]))?;
    ensure!(
        autoreleasepool(|_| status(app, group))?.ours,
        "{}",
        crate::i18n::tf("请核对 {0} 的系统默认应用", &[&name])
    );
    Ok(())
}

pub(super) async fn request(exe: &Path, changes: &Changes) -> Result<String> {
    let app = bundle(exe)?;
    // The API needs an application, not a null handler. On an explicit
    // uncheck let the user choose the replacement, never pick one for them.
    let mut replacements = Vec::new();
    for group in autoreleasepool(|_| grouped(&changes.release))? {
        if !autoreleasepool(|_| status(app, group.clone()))?.ours {
            continue;
        }
        let path = rfd::AsyncFileDialog::new()
            .set_directory("/Applications")
            .set_title(crate::i18n::tf(
                "为 {0} 选择其他默认应用",
                &[&label(&group)],
            ))
            .add_filter(crate::i18n::tr("应用程序"), &["app"])
            .pick_file()
            .await
            .context(crate::i18n::tr("已取消，保留原有打开方式"))?
            .path()
            .canonicalize()?;
        ensure!(
            path != app
                && path.extension().is_some_and(|ext| ext == "app")
                && path.join("Contents/Info.plist").is_file(),
            crate::i18n::tr("请选择其他应用程序")
        );
        replacements.push((path, group));
    }
    for group in autoreleasepool(|_| grouped(&changes.bind))? {
        set_default(app, group).await?;
    }
    for (path, group) in replacements {
        set_default(&path, group).await?;
    }
    Ok(crate::i18n::tr("已核对默认应用").to_owned())
}
