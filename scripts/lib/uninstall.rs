//! Only the installed application owns the confirmation UI and removal logic.
#![no_std]
#![no_main]
#![windows_subsystem = "windows"]

use core::{
    ffi::c_void,
    mem::{MaybeUninit, size_of},
    ptr::null,
};

const APP: &str = env!("UNINSTALL_APP");
const COMMAND: &str = concat!(env!("UNINSTALL_APP"), " --uninstall");
const CAPACITY: usize = 32768;

#[repr(C)]
struct StartupInfo {
    size: u32,
    reserved: *const u16,
    desktop: *const u16,
    title: *const u16,
    position: [u32; 2],
    dimensions: [u32; 2],
    characters: [u32; 2],
    fill: u32,
    flags: u32,
    show: u16,
    reserved_size: u16,
    reserved_data: *const u8,
    handles: [*const c_void; 3],
}

#[repr(C)]
struct ProcessInfo {
    process: *mut c_void,
    thread: *mut c_void,
    process_id: u32,
    thread_id: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleFileNameW(module: *const c_void, path: *mut u16, size: u32) -> u32;
    fn GetFileAttributesW(path: *const u16) -> u32;
    fn CreateProcessW(
        app: *const u16,
        command: *mut u16,
        process_security: *const c_void,
        thread_security: *const c_void,
        inherit: i32,
        flags: u32,
        environment: *const c_void,
        directory: *const u16,
        startup: *mut StartupInfo,
        info: *mut ProcessInfo,
    ) -> i32;
    fn GetLastError() -> u32;
    fn FormatMessageW(
        flags: u32,
        source: *const c_void,
        code: u32,
        language: u32,
        buffer: *mut u16,
        size: u32,
        args: *const c_void,
    ) -> u32;
    fn ExitProcess(status: u32) -> !;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(owner: *const c_void, text: *const u16, title: *const u16, flags: u32) -> i32;
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    unsafe { ExitProcess(1) }
}

// One call on the entry thread. Keep large UTF-16 buffers in zero-filled BSS.
#[unsafe(no_mangle)]
pub extern "C" fn launch() -> ! {
    static mut PATH: [u16; CAPACITY] = [0; CAPACITY];
    static mut DIR: [u16; CAPACITY] = [0; CAPACITY];
    let (path, dir) = unsafe { (&mut *(&raw mut PATH), &mut *(&raw mut DIR)) };
    let n = unsafe { GetModuleFileNameW(null(), dir.as_mut_ptr(), CAPACITY as u32) } as usize;
    if n == 0 || n >= CAPACITY {
        fail(unsafe { GetLastError() });
    }
    let mut prefix = 0;
    for (i, &unit) in dir[..n].iter().enumerate() {
        path[i] = unit;
        if unit == b'\\' as u16 {
            prefix = i + 1;
        }
    }
    if prefix == 0 {
        fail(123); // ERROR_INVALID_NAME
    }
    // A renamed or hard-linked launcher must never keep launching itself.
    if n - prefix == APP.len()
        && dir[prefix..n]
            .iter()
            .zip(APP.bytes())
            .all(|(&unit, byte)| unit <= 127 && (unit as u8).eq_ignore_ascii_case(&byte))
    {
        fail(193); // ERROR_BAD_EXE_FORMAT
    }
    dir[prefix] = 0;
    if prefix + APP.len() >= CAPACITY {
        fail(206); // ERROR_FILENAME_EXCED_RANGE
    }
    for (i, byte) in APP.bytes().enumerate() {
        path[prefix + i] = byte as u16;
    }
    path[prefix + APP.len()] = 0;
    let attributes = unsafe { GetFileAttributesW(path.as_ptr()) };
    if attributes == u32::MAX {
        fail(unsafe { GetLastError() });
    }
    if attributes & (0x10 | 0x400) != 0 {
        fail(5); // Refuse directories and reparse points.
    }

    // lpApplicationName is absolute. argv[0] and the sole argument are fixed.
    let mut command = [0u16; COMMAND.len() + 1];
    for (unit, byte) in command.iter_mut().zip(COMMAND.bytes()) {
        *unit = byte as u16;
    }
    let mut startup: StartupInfo = unsafe { core::mem::zeroed() };
    startup.size = size_of::<StartupInfo>() as u32;
    let mut info = MaybeUninit::uninit();
    unsafe {
        if CreateProcessW(
            path.as_ptr(),
            command.as_mut_ptr(),
            null(),
            null(),
            0,
            0,
            null(),
            dir.as_ptr(),
            &mut startup,
            info.as_mut_ptr(),
        ) == 0
        {
            fail(GetLastError());
        }
        // Exiting immediately releases both process handles and the launcher file.
        ExitProcess(0)
    }
}

fn fail(code: u32) -> ! {
    let mut message = MaybeUninit::<[u16; 512]>::uninit();
    let mut title = [0u16; APP.len() + 1];
    for (unit, byte) in title.iter_mut().zip(APP.bytes()) {
        *unit = byte as u16;
    }
    unsafe {
        // Use the system's localized message without expanding parameter inserts.
        if FormatMessageW(
            0x1200,
            null(),
            code,
            0,
            message.as_mut_ptr().cast(),
            512,
            null(),
        ) != 0
        {
            MessageBoxW(null(), message.as_ptr().cast(), title.as_ptr(), 0x10);
        }
        ExitProcess(code.max(1))
    }
}
