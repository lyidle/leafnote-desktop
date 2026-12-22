use super::*;
use objc2::{
    class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyObject, Bool},
};
use objc2_foundation::{NSData, NSString, NSURL, NSURLBookmarkResolutionOptions};

fn icon(bytes: &[u8]) -> Option<Retained<AnyObject>> {
    let data = NSData::with_bytes(bytes);
    // SAFETY: AppKit is loaded by GPUI. NSImage copies its PNG from NSData.
    unsafe {
        let image: objc2::rc::Allocated<AnyObject> = msg_send![class!(NSImage), alloc];
        msg_send![image,initWithData:&*data]
    }
}

pub(super) fn dock(bytes: &[u8]) {
    if let Some(image) = icon(bytes) {
        // Only the foreground GPUI task may change the Dock icon.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let _: () = msg_send![app,setApplicationIconImage:&*image];
        }
    }
}

fn resolves_to(path: &Path, application: &Path) -> bool {
    let Some(url) = NSURL::from_file_path(path) else {
        return false;
    };
    let options =
        NSURLBookmarkResolutionOptions::WithoutUI | NSURLBookmarkResolutionOptions::WithoutMounting;
    NSURL::URLByResolvingAliasFileAtURL_options_error(&url, options)
        .ok()
        .and_then(|v| v.to_file_path())
        .is_some_and(|p| p == application)
}

pub(super) fn refresh(exe: &Path, bytes: &[u8]) {
    let Some(contents) = exe.parent().and_then(Path::parent) else {
        return;
    };
    if !contents.ends_with("Contents") || !exe.starts_with(contents.join("MacOS")) {
        return;
    }
    let Some(bundle) = contents
        .parent()
        .filter(|p| p.extension().is_some_and(|e| e == "app"))
    else {
        return;
    };
    autoreleasepool(|_| {
        let Some(image) = icon(bytes) else {
            return;
        };
        let Some(dirs) = directories::UserDirs::new() else {
            return;
        };
        let applications = dirs.home_dir().join("Applications");
        let roots = dirs
            .desktop_dir()
            .into_iter()
            .chain([applications.as_path()]);
        for entry in roots
            .filter(|d| std::fs::symlink_metadata(d).is_ok_and(|m| m.is_dir()))
            .flat_map(entries)
        {
            let Some(name) = entry.to_str() else {
                continue;
            };
            if !resolves_to(&entry, bundle)
                || !std::fs::symlink_metadata(&entry).is_ok_and(|m| m.is_file())
            {
                continue;
            }
            let name = NSString::from_str(name);
            // NSWorkspace allows serialized background writes. Only update
            // Finder alias files. Never write to the signed application bundle.
            unsafe {
                let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
                let _: Bool = msg_send![workspace,setIcon:&*image,forFile:&*name,options:0usize];
            }
        }
    });
}
