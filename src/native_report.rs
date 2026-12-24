//! A small fixed report within the pointer's work area, also linked into the standalone installer.
//! Startup / panic reporting must work without GPUI, a functioning GPU or a profile.
#[cfg(windows)]
pub use win::show;

#[cfg(windows)]
mod win {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{DRAWITEMSTRUCT, ODS_SELECTED},
            WindowsAndMessaging::*,
        },
    };

    // COLORREF (BGR). Match the default pale-blue surface and ink.
    const PAPER: u32 = 0xfcf6f2;
    const ACCENT: u32 = 0x9e5838;
    const TEXT: u32 = 0x301c15;
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn work_area() -> RECT {
        // The crash reporter can run before the desktop toolkit has a display.
        unsafe {
            let mut cursor = POINT::default();
            GetCursorPos(&mut cursor);
            let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info) != 0 {
                return info.rcWork;
            }
            let mut work = RECT {
                right: GetSystemMetrics(SM_CXSCREEN),
                bottom: GetSystemMetrics(SM_CYSCREEN),
                ..Default::default()
            };
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0);
            work
        }
    }

    // Only native messages sent to controls we create are consumed here.
    // All resources are local to one report. There is no hook into other windows.
    unsafe extern "system" fn procedure(
        hwnd: HWND,
        message: u32,
        wp: WPARAM,
        lp: LPARAM,
    ) -> LRESULT {
        unsafe {
            match message {
                WM_COMMAND if wp & 0xffff == 1 => {
                    DestroyWindow(hwnd);
                    0
                }
                WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
                    let dc = wp as HDC;
                    SetTextColor(
                        dc,
                        if GetDlgCtrlID(lp as HWND) == 2 {
                            ACCENT
                        } else {
                            TEXT
                        },
                    );
                    SetBkColor(dc, PAPER);
                    SetDCBrushColor(dc, PAPER);
                    GetStockObject(DC_BRUSH) as LRESULT
                }
                WM_ERASEBKGND => {
                    let mut bounds = RECT::default();
                    GetClientRect(hwnd, &mut bounds);
                    SetDCBrushColor(wp as HDC, PAPER);
                    FillRect(wp as HDC, &bounds, GetStockObject(DC_BRUSH));
                    SetDCBrushColor(wp as HDC, 0xcdbcae);
                    FrameRect(wp as HDC, &bounds, GetStockObject(DC_BRUSH));
                    1
                }
                WM_DRAWITEM if wp == 1 && lp != 0 => {
                    let item = &*(lp as *const DRAWITEMSTRUCT);
                    let dc = item.hDC;
                    let mut bounds = item.rcItem;
                    let prev = SaveDC(dc);
                    SetDCBrushColor(dc, PAPER);
                    FillRect(dc, &bounds, GetStockObject(DC_BRUSH));
                    SetDCBrushColor(
                        dc,
                        if item.itemState & ODS_SELECTED != 0 {
                            TEXT
                        } else {
                            ACCENT
                        },
                    );
                    SelectObject(dc, GetStockObject(DC_BRUSH));
                    SelectObject(dc, GetStockObject(NULL_PEN));
                    RoundRect(dc, 0, 0, bounds.right, bounds.bottom, 14, 14);
                    let font = SendMessageW(item.hwndItem, WM_GETFONT, 0, 0);
                    if font != 0 {
                        SelectObject(dc, font as HGDIOBJ);
                    }
                    SetTextColor(dc, 0xffffff);
                    SetBkMode(dc, TRANSPARENT as i32);
                    let mut caption = [0u16; 80];
                    GetWindowTextW(item.hwndItem, caption.as_mut_ptr(), 80);
                    DrawTextW(
                        dc,
                        caption.as_ptr(),
                        -1,
                        &mut bounds,
                        DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX,
                    );
                    RestoreDC(dc, prev);
                    1
                }
                _ => DefWindowProcW(hwnd, message, wp, lp),
            }
        }
    }
    pub fn show(title: &str, message: &str, dismiss: &str) {
        present(
            title,
            message,
            dismiss,
            #[cfg(test)]
            None,
        );
    }
    fn present(title: &str, message: &str, dismiss: &str, #[cfg(test)] inspect: Option<fn(HWND)>) {
        // No borrowed pointers outlive CreateWindowExW. Child controls own copies of
        // all text. This loop dispatches only the report and its children.
        unsafe {
            let class = wide("DesktopDiagnosticReport");
            let instance = GetModuleHandleW(null());
            let def = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: class.as_ptr(),
                ..Default::default()
            };
            RegisterClassW(&def);
            let dc = GetDC(null_mut());
            let scale = GetDeviceCaps(dc, LOGPIXELSX as i32).clamp(96, 288);
            ReleaseDC(null_mut(), dc);
            let px = |n: i32| n * scale / 96;
            let area = work_area();
            let width = px(480).min(area.right - area.left);
            let height = px(224).min(area.bottom - area.top);
            let parent = CreateWindowExW(
                WS_EX_APPWINDOW,
                class.as_ptr(),
                wide(title).as_ptr(),
                WS_POPUP,
                area.left + (area.right - area.left - width) / 2,
                area.top + (area.bottom - area.top - height) / 2,
                width,
                height,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if parent.is_null() {
                return;
            }
            let face = wide("Microsoft YaHei UI");
            let font = |size, weight| {
                CreateFontW(
                    -px(size),
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    0,
                    0,
                    CLEARTYPE_QUALITY as u32,
                    0,
                    face.as_ptr(),
                )
            };
            let heading = font(19, 600);
            let body = font(14, 400);
            let add = |class: &str,
                       label: &str,
                       flags: u32,
                       control: usize,
                       left,
                       top,
                       w,
                       h,
                       f: HFONT| {
                let child = CreateWindowExW(
                    0,
                    wide(class).as_ptr(),
                    wide(label).as_ptr(),
                    WS_CHILD | WS_VISIBLE | flags,
                    left,
                    top,
                    w,
                    h,
                    parent,
                    control as HMENU,
                    instance,
                    null(),
                );
                SendMessageW(child, WM_SETFONT, f as WPARAM, 0);
                child
            };
            let margin = px(20).min(width / 8).min(height / 10);
            let title_h = px(30).min(height / 6);
            let button_w = px(108).min(width - margin * 2);
            let button_h = px(34).min(height / 5);
            let detail_y = title_h + margin * 3 / 2;
            add(
                "STATIC",
                title,
                0x80,
                2,
                margin,
                margin,
                width - margin * 2,
                title_h,
                heading,
            );
            let text = message.replace("\r\n", "\n").replace('\n', "\r\n");
            add(
                "EDIT",
                &text,
                ES_MULTILINE as u32 | ES_READONLY as u32 | ES_AUTOVSCROLL as u32 | WS_VSCROLL,
                3,
                margin,
                detail_y,
                width - margin * 2,
                height - detail_y - button_h - margin * 2,
                body,
            );
            add(
                "BUTTON",
                dismiss,
                BS_OWNERDRAW as u32 | WS_TABSTOP,
                1,
                width - button_w - margin,
                height - button_h - margin,
                button_w,
                button_h,
                body,
            );
            #[cfg(test)]
            if let Some(check) = inspect {
                check(parent);
                DestroyWindow(parent);
                DeleteObject(body);
                DeleteObject(heading);
                UnregisterClassW(class.as_ptr(), instance);
                return;
            }
            ShowWindow(parent, SW_SHOWNORMAL);
            SetForegroundWindow(parent);
            let mut msg = MSG::default();
            while IsWindow(parent) != 0 && GetMessageW(&mut msg, parent, 0, 0) > 0 {
                if msg.message == WM_KEYDOWN && matches!(msg.wParam, 13 | 27) {
                    DestroyWindow(parent);
                    break;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if IsWindow(parent) != 0 {
                DestroyWindow(parent);
            }
            DeleteObject(body);
            DeleteObject(heading);
            UnregisterClassW(class.as_ptr(), instance);
        }
    }

    #[test]
    fn startup_report_has_its_own_hidden_window_and_copyable_details() {
        use std::sync::atomic::{AtomicBool, Ordering};
        static CHECKED: AtomicBool = AtomicBool::new(false);
        present(
            "Test",
            "before\nafter",
            "Dismiss",
            Some(|hwnd| unsafe {
                assert_eq!(IsWindowVisible(hwnd), 0);
                assert_eq!(GetAncestor(hwnd, GA_ROOT), hwnd);
                assert_eq!(GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION, 0);
                let area = work_area();
                let mut frame = RECT::default();
                assert_ne!(GetWindowRect(hwnd, &mut frame), 0);
                assert!(frame.left >= area.left && frame.right <= area.right);
                assert!(frame.top >= area.top && frame.bottom <= area.bottom);
                for control in [1, 2, 3] {
                    let mut bounds = RECT::default();
                    assert_ne!(GetWindowRect(GetDlgItem(hwnd, control), &mut bounds), 0);
                    assert!(bounds.left > frame.left && bounds.right < frame.right);
                    assert!(bounds.top > frame.top && bounds.bottom < frame.bottom);
                }
                let edit = GetDlgItem(hwnd, 3);
                assert_eq!(GetParent(edit), hwnd);
                assert_ne!(GetWindowLongW(edit, GWL_STYLE) & ES_READONLY, 0);
                let mut buffer = [0u16; 64];
                let size = GetWindowTextW(edit, buffer.as_mut_ptr(), 64);
                assert_eq!(
                    String::from_utf16_lossy(&buffer[..size as usize]),
                    "before\r\nafter"
                );
                assert!(!GetDlgItem(hwnd, 1).is_null());
                CHECKED.store(true, Ordering::Relaxed);
            }),
        );
        assert!(CHECKED.load(Ordering::Relaxed));
    }
}

#[cfg(target_os = "macos")]
objc2::define_class!(
    // SAFETY: NSObject has no subclass obligations, and this class owns no
    // state. AppKit dispatches the button action on the main thread.
    #[unsafe(super(objc2::runtime::NSObject))]
    #[thread_kind = objc2::MainThreadOnly]
    struct ReportAction;

    impl ReportAction {
        // NSControl sends its sender. NSApplication.stopModal takes *no*
        // arguments, so it cannot be used directly as a one-argument action.
        #[unsafe(method(dismissReport:))]
        fn dismiss_report(_sender: &objc2::runtime::AnyObject) {
            // SAFETY: the only sender is our Close button, installed below
            // before entering the main-thread runModalForWindow: loop.
            unsafe {
                let app: *mut objc2::runtime::AnyObject = objc2::msg_send![objc2::class!(NSApplication), sharedApplication];
                let _: () = objc2::msg_send![app, stopModal];
            }
        }
    }
);

#[cfg(target_os = "macos")]
pub fn show(title: &str, message: &str, dismiss: &str) {
    use objc2::{ClassType as _, class, msg_send, rc::autoreleasepool, runtime::AnyObject, sel};
    use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}
    // Startup and the independent crash process always call this on the main thread.
    autoreleasepool(|_| unsafe {
        let rect =
            |x, y, width, height| NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: bool = msg_send![app,setActivationPolicy:0isize];
        let mouse: NSPoint = msg_send![class!(NSEvent), mouseLocation];
        let screens: *mut AnyObject = msg_send![class!(NSScreen), screens];
        let count: usize = msg_send![screens, count];
        let mut screen: *mut AnyObject = msg_send![class!(NSScreen), mainScreen];
        for n in 0..count {
            let candidate: *mut AnyObject = msg_send![screens, objectAtIndex:n];
            let frame: NSRect = msg_send![candidate, frame];
            if (frame.origin.x..frame.origin.x + frame.size.width).contains(&mouse.x)
                && (frame.origin.y..frame.origin.y + frame.size.height).contains(&mouse.y)
            {
                screen = candidate;
                break;
            }
        }
        if screen.is_null() {
            return;
        }
        let work: NSRect = msg_send![screen, visibleFrame];
        let (width, height) = (work.size.width.min(480.), work.size.height.min(224.));
        let frame = rect(
            work.origin.x + (work.size.width - width) / 2.,
            work.origin.y + (work.size.height - height) / 2.,
            width,
            height,
        );
        // A full-size content view preserves AppKit keyboard focus without a visible title strip.
        let window: *mut AnyObject = msg_send![class!(NSWindow), alloc];
        let window: *mut AnyObject = msg_send![
            window, initWithContentRect: frame,
            styleMask: (1usize | (1usize << 15)), backing: 2usize, defer: false
        ];
        if window.is_null() {
            return;
        }
        let _: () = msg_send![window,setReleasedWhenClosed:false];
        let _: () = msg_send![window,setTitle:&*NSString::from_str(title)];
        let _: () = msg_send![window,setTitleVisibility:1isize];
        let _: () = msg_send![window,setTitlebarAppearsTransparent:true];
        let _: () = msg_send![window,setMovable:false];
        let _: () = msg_send![window,setFrame:frame, display:false];
        let content: *mut AnyObject = msg_send![window, contentView];
        let heading: *mut AnyObject =
            msg_send![class!(NSTextField),labelWithString:&*NSString::from_str(title)];
        let bold: *mut AnyObject = msg_send![class!(NSFont),boldSystemFontOfSize:18f64];
        let _: () = msg_send![heading,setFont:bold];
        let _: () = msg_send![heading,setFrame:rect(20.,height - 46.,width - 40.,26.)];
        let _: () = msg_send![content,addSubview:heading];
        let scroll: *mut AnyObject = msg_send![class!(NSScrollView), alloc];
        let scroll: *mut AnyObject =
            msg_send![scroll,initWithFrame:rect(16.,64.,width - 32.,height - 120.)];
        let _: () = msg_send![scroll,setHasVerticalScroller:true];
        let _: () = msg_send![scroll,setAutohidesScrollers:true];
        let _: () = msg_send![scroll,setDrawsBackground:false];
        let body: *mut AnyObject = msg_send![class!(NSTextView), alloc];
        let body: *mut AnyObject =
            msg_send![body,initWithFrame:rect(0.,0.,width - 32.,height - 120.)];
        let _: () = msg_send![body,setString:&*NSString::from_str(message)];
        let _: () = msg_send![body,setEditable:false];
        let _: () = msg_send![body,setDrawsBackground:false];
        let _: () = msg_send![body,setAutoresizingMask:2usize];
        let font: *mut AnyObject = msg_send![class!(NSFont),systemFontOfSize:15f64];
        let _: () = msg_send![body,setFont:font];
        let _: () = msg_send![body,setSelectable:true];
        let _: () = msg_send![scroll,setDocumentView:body];
        let _: () = msg_send![content,addSubview:scroll];
        let _: () = msg_send![body, release];
        let _: () = msg_send![scroll, release];
        let button: *mut AnyObject = msg_send![
            class!(NSButton), buttonWithTitle: &*NSString::from_str(dismiss),
            target: ReportAction::class(), action: sel!(dismissReport:)
        ];
        let _: () = msg_send![button,setFrame:rect(width - 132.,14.,116.,40.)];
        let _: () = msg_send![button,setKeyEquivalent:&*NSString::from_str("\r")];
        let _: () = msg_send![content,addSubview:button];
        let _: () = msg_send![app,activateIgnoringOtherApps:true];
        let _: isize = msg_send![app,runModalForWindow:window];
        let _: () = msg_send![window, close];
        let _: () = msg_send![window, release];
    });
}

#[cfg(target_os = "linux")]
pub fn show(title: &str, message: &str, _: &str) {
    eprintln!("{title}: {message}");
    if std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some() {
        // Keep the error as data. Never pass it through a shell or interpret markup.
        let _ = std::process::Command::new("zenity")
            .args([
                "--error",
                "--no-markup",
                "--title",
                title,
                "--text",
                message,
            ])
            .status();
    }
}
