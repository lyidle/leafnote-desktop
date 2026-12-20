//! Ask the Windows Shell about the *specific executable* selected by the
//! user. Some Windows versions return S_OK without changing the association.
//! Callers always check the effective handler independently afterwards.
use super::*;
use ::windows::{
    Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        UI::Shell::{ASSOC_FILTER_NONE, SHAssocEnumHandlers},
    },
    core::{PCWSTR, PWSTR},
};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: this guard is created only after successful initialization
        // and remains on the current worker thread.
        unsafe { CoUninitialize() };
    }
}

fn owned_string(p: PWSTR) -> Option<String> {
    if p.is_null() {
        return None;
    }
    // SAFETY: IAssocHandler returns NUL-terminated CoTaskMem allocations.
    let value = unsafe { p.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(p.0.cast())) };
    value
}

pub(super) fn request(exe: &Path, ext: &str) -> Result<()> {
    // SAFETY: scope all COM handles to this synchronous call.
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if hr.is_err() && hr != RPC_E_CHANGED_MODE {
        return Ok(());
    }
    let _apartment = hr.is_ok().then(|| Apartment);
    let name = wide(&format!(".{ext}"));
    // SAFETY: name is a NUL-terminated extension; COM is initialized.
    let Ok(list) = (unsafe { SHAssocEnumHandlers(PCWSTR(name.as_ptr()), ASSOC_FILTER_NONE) })
    else {
        return Ok(());
    };
    let ours = exe.to_string_lossy().to_lowercase();
    loop {
        let mut one = [None];
        // SAFETY: the enumerator is valid and one slot is supplied.
        if unsafe { list.Next(&mut one, None) }.is_err() {
            break;
        }
        let Some(handler) = one[0].take() else { break };
        // SAFETY: handler is a live interface in this apartment.
        let Some(path) = (unsafe { handler.GetName() }).ok().and_then(owned_string) else {
            continue;
        };
        if path.to_lowercase() != ours {
            continue;
        }
        let title = unsafe { handler.GetUIName() }
            .ok()
            .and_then(owned_string)
            .unwrap_or_else(|| crate::i18n::tr(crate::ui::NAME).to_owned());
        let title = wide(&title);
        // SAFETY: the verified handler and the string remain alive for the call.
        if let Err(err) = unsafe { handler.MakeDefault(PCWSTR(title.as_ptr())) } {
            let code = err.code().0 as u32;
            ensure!(
                !matches!(code, 0x800704C7 | 0x80004004),
                crate::i18n::tr("已取消更改，保留系统当前选择")
            );
        }
        break;
    }
    Ok(())
}
