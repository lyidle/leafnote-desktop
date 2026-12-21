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
    fn GetThreadErrorMode() -> u32;
    fn SetThreadErrorMode(mode: u32, old: *mut u32) -> i32;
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

type Handle = *const c_void;

#[derive(Clone, Copy)]
#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

// DRAWITEMSTRUCT for the only owner-drawn control, the dismiss button.
#[repr(C)]
struct DrawItem {
    kind: u32,
    id: u32,
    index: u32,
    action: u32,
    state: u32,
    control: Handle,
    dc: Handle,
    rect: Rect,
    data: usize,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn DialogBoxParamW(
        module: Handle,
        template: *const u16,
        owner: Handle,
        callback: unsafe extern "system" fn(Handle, u32, usize, isize) -> isize,
        param: isize,
    ) -> isize;
    fn EndDialog(window: Handle, result: isize) -> i32;
    fn SetDlgItemTextW(window: Handle, id: i32, text: *const u16) -> i32;
    fn GetDlgCtrlID(control: Handle) -> i32;
    fn GetWindowTextW(window: Handle, text: *mut u16, limit: i32) -> i32;
    fn SendMessageW(window: Handle, msg: u32, wp: usize, lp: isize) -> isize;
    fn FillRect(dc: Handle, rect: *const Rect, brush: Handle) -> i32;
    fn DrawTextW(dc: Handle, text: *const u16, len: i32, rect: *mut Rect, flags: u32) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn GetStockObject(index: i32) -> Handle;
    fn SetDCBrushColor(dc: Handle, color: u32) -> u32;
    fn SetTextColor(dc: Handle, color: u32) -> u32;
    fn SetBkColor(dc: Handle, color: u32) -> u32;
    fn SetBkMode(dc: Handle, mode: i32) -> i32;
    fn SelectObject(dc: Handle, object: Handle) -> Handle;
    fn RoundRect(dc: Handle, x: i32, y: i32, right: i32, bottom: i32, rx: i32, ry: i32) -> i32;
    fn SaveDC(dc: Handle) -> i32;
    fn RestoreDC(dc: Handle, state: i32) -> i32;
}

// Keep the diagnostics surface and accent in sync with src/native_report.rs.
const PAPER: u32 = 0xfcf6f2;
const ACCENT: u32 = 0x9e5838;
const TEXT: u32 = 0x301c15;
const DC_BRUSH: i32 = 18;

unsafe extern "system" fn report(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        match msg {
            0x0110 => {
                // WM_INITDIALOG
                SetDlgItemTextW(hwnd, 3, lp as *const u16);
                1
            }
            0x0111 if matches!(wp & 0xffff, 1 | 2) => {
                // IDOK, IDCANCEL / Esc
                EndDialog(hwnd, 1);
                1
            }
            0x0010 => {
                // WM_CLOSE
                EndDialog(hwnd, 1);
                1
            }
            0x0133 | 0x0136 | 0x0138 => {
                // WM_CTLCOLOREDIT, WM_CTLCOLORDLG, WM_CTLCOLORSTATIC
                let dc = wp as Handle;
                SetDCBrushColor(dc, PAPER);
                SetBkColor(dc, PAPER);
                SetTextColor(
                    dc,
                    if GetDlgCtrlID(lp as Handle) == 4 {
                        ACCENT
                    } else {
                        TEXT
                    },
                );
                GetStockObject(DC_BRUSH) as isize
            }
            0x002b if wp == 1 && lp != 0 => {
                // WM_DRAWITEM
                let item = &*(lp as *const DrawItem);
                let dc = item.dc;
                let saved = SaveDC(dc);
                let brush = GetStockObject(DC_BRUSH);
                SetDCBrushColor(dc, PAPER);
                FillRect(dc, &item.rect, brush);
                SetDCBrushColor(dc, if item.state & 1 != 0 { TEXT } else { ACCENT });
                SelectObject(dc, brush);
                SelectObject(dc, GetStockObject(8)); // NULL_PEN
                let mut rect = item.rect;
                let radius = rect.bottom / 3;
                RoundRect(dc, 0, 0, rect.right, rect.bottom, radius, radius);
                let mut label = [0u16; 48];
                let len = GetWindowTextW(item.control, label.as_mut_ptr(), 48);
                let font = SendMessageW(item.control, 0x31, 0, 0); // WM_GETFONT
                if font != 0 {
                    SelectObject(dc, font as Handle);
                }
                SetTextColor(dc, 0xffffff);
                SetBkMode(dc, 1);
                DrawTextW(dc, label.as_ptr(), len, &mut rect, 0x825); // single line, centered
                RestoreDC(dc, saved);
                1
            }
            _ => 0,
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    unsafe { ExitProcess(1) }
}

// One call on the entry thread. Keep large UTF-16 buffers in zero-filled BSS.
#[unsafe(no_mangle)]
pub extern "C" fn launch() -> ! {
    // Return file errors here without changing policy for the installed app.
    unsafe {
        SetThreadErrorMode(GetThreadErrorMode() | 0x8001, core::ptr::null_mut());
    }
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
    // Preserve a useful diagnostic even if the OS has no text for this code.
    // FormatMessage never interpolates unknown insertion strings.
    const { assert!(APP.len() + 15 + 512 <= 576) };
    let mut buffer = MaybeUninit::<[u16; 576]>::uninit();
    let text = buffer.as_mut_ptr().cast::<u16>();
    unsafe {
        let mut cursor = text;
        for byte in APP.bytes().chain(b"   0x".iter().copied()) {
            cursor.write(byte as u16);
            cursor = cursor.add(1);
        }
        for shift in (0..8).rev() {
            let digit = (code >> (shift * 4)) & 15;
            cursor.write(b"0123456789ABCDEF"[digit as usize] as u16);
            cursor = cursor.add(1);
        }
        cursor.write(13);
        cursor.add(1).write(10);
        let detail = cursor.add(2);
        if FormatMessageW(0x1200, null(), code, 0, detail, 512, null()) == 0 {
            detail.write(0);
        }
        DialogBoxParamW(null(), 81 as *const u16, null(), report, text as isize);
        ExitProcess(code.max(1))
    }
}
