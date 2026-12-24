use super::Portal;
use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char},
    ptr,
};

thread_local! {
    static HOST: RefCell<Portal> = RefCell::new(Portal::default());
}

/// # Safety
/// The ArkUI bridge supplies three valid, NUL-terminated UTF-8 buffers for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn app_request(
    op: *const c_char,
    a: *const c_char,
    b: *const c_char,
    n: i64,
) -> *mut c_char {
    if op.is_null() || a.is_null() || b.is_null() {
        return ptr::null_mut();
    }
    let [Ok(op), Ok(a), Ok(b)] = [op, a, b].map(|p| unsafe { CStr::from_ptr(p) }.to_str()) else {
        return ptr::null_mut();
    };
    HOST.with_borrow_mut(|host| host.request(op, a, b, n).ok())
        .and_then(|response| CString::new(response).ok())
        .map_or(ptr::null_mut(), CString::into_raw)
}

/// # Safety
/// The result must come from app_request and be passed back exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn app_release(value: *mut c_char) {
    if !value.is_null() {
        drop(unsafe { CString::from_raw(value) });
    }
}
