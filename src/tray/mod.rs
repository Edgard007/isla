use std::{cell::RefCell, thread};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM},
        UI::{
            Shell::{
                Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
                NOTIFYICONDATAW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
                DispatchMessageW, GetCursorPos, GetMessageW, LoadIconW, PostMessageW,
                RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, TrackPopupMenu,
                TranslateMessage, IDI_APPLICATION, MF_STRING, MSG, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
                TPM_RETURNCMD, WM_DESTROY, WM_LBUTTONDBLCLK, WM_NULL, WM_RBUTTONUP, WNDCLASSW,
                WS_EX_NOACTIVATE,
            },
        },
    },
};
use winit::event_loop::EventLoopProxy;

use crate::AppEvent;

const WM_TRAY: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 1;
const IDM_SHOW: u32 = 1001;
const IDM_SETTINGS: u32 = 1002;
const IDM_UPDATE: u32 = 1003;
const IDM_QUIT: u32 = 1004;
const IDM_PAUSE: u32 = 1005;

thread_local! {
    static WM_TASKBARCREATED: RefCell<u32> = const { RefCell::new(0) };
}

thread_local! {
    static TRAY_PROXY: RefCell<Option<EventLoopProxy<AppEvent>>> =
        const { RefCell::new(None) };
}

/// Keeps the tray background thread alive.
pub struct TrayHandle {
    _thread: thread::JoinHandle<()>,
}

impl TrayHandle {
    /// Spawns a message-only window thread and registers the system tray icon.
    pub fn spawn(proxy: EventLoopProxy<AppEvent>) -> anyhow::Result<Self> {
        let handle = thread::Builder::new()
            .name("isla-tray".into())
            .spawn(move || {
                TRAY_PROXY.with(|p| *p.borrow_mut() = Some(proxy));
                tray_thread();
            })?;
        Ok(Self { _thread: handle })
    }
}

fn tray_thread() {
    // SAFETY: Win32 window class registration and message-loop for tray icon.
    unsafe {
        let class_name: Vec<u16> = "IslaTrayClass\0".encode_utf16().collect();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray_wndproc),
            hInstance: HINSTANCE(0),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_NOACTIVATE,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(std::ptr::null()),
            Default::default(),
            0,
            0,
            0,
            0,
            HWND(-3isize), // HWND_MESSAGE
            None,
            HINSTANCE(0),
            None,
        );

        if hwnd.0 == 0 {
            return;
        }

        // Register the TaskbarCreated broadcast so we can re-add our icon if Explorer restarts.
        let taskbar_created_msg = RegisterWindowMessageW(windows::core::w!("TaskbarCreated"));
        WM_TASKBARCREATED.with(|v| *v.borrow_mut() = taskbar_created_msg);

        add_tray_icon(hwnd);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, hwnd, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        remove_tray_icon(hwnd);
    }
}

unsafe extern "system" fn tray_wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Check for TaskbarCreated before the static match so we can re-register on Explorer restart.
    let taskbar_msg = WM_TASKBARCREATED.with(|v| *v.borrow());
    if taskbar_msg != 0 && msg == taskbar_msg {
        add_tray_icon(hwnd);
        return LRESULT(0);
    }

    match msg {
        WM_TRAY => {
            let event = lp.0 as u32;
            if event == WM_RBUTTONUP || event == WM_LBUTTONDBLCLK {
                let _ = SetForegroundWindow(hwnd);
                show_context_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            remove_tray_icon(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn show_context_menu(hwnd: HWND) {
    let menu = match CreatePopupMenu() {
        Ok(m) => m,
        Err(_) => return,
    };

    let show: Vec<u16> = "Show / Hide Island\0".encode_utf16().collect();
    let pause: Vec<u16> = "Pause Island\0".encode_utf16().collect();
    let settings: Vec<u16> = "Settings\0".encode_utf16().collect();
    let update: Vec<u16> = "Check for Updates\0".encode_utf16().collect();
    let quit: Vec<u16> = "Quit Isla\0".encode_utf16().collect();

    let _ = AppendMenuW(menu, MF_STRING, IDM_SHOW as usize, PCWSTR(show.as_ptr()));
    let _ = AppendMenuW(menu, MF_STRING, IDM_PAUSE as usize, PCWSTR(pause.as_ptr()));
    let _ = AppendMenuW(
        menu,
        MF_STRING,
        IDM_SETTINGS as usize,
        PCWSTR(settings.as_ptr()),
    );
    let _ = AppendMenuW(
        menu,
        MF_STRING,
        IDM_UPDATE as usize,
        PCWSTR(update.as_ptr()),
    );
    let _ = AppendMenuW(menu, MF_STRING, IDM_QUIT as usize, PCWSTR(quit.as_ptr()));

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);

    let choice = TrackPopupMenu(
        menu,
        TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD,
        pt.x,
        pt.y,
        0,
        hwnd,
        None,
    );
    let _ = DestroyMenu(menu);

    let ev = match choice.0 as u32 {
        IDM_SHOW => Some(AppEvent::ToggleVisible),
        IDM_PAUSE => Some(AppEvent::PauseIsland),
        IDM_SETTINGS => Some(AppEvent::OpenSettings),
        IDM_UPDATE => Some(AppEvent::CheckUpdate),
        IDM_QUIT => Some(AppEvent::Quit),
        _ => None,
    };
    if let Some(e) = ev {
        TRAY_PROXY.with(|p| {
            if let Some(proxy) = p.borrow().as_ref() {
                let _ = proxy.send_event(e);
            }
        });
    }

    let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
}

unsafe fn add_tray_icon(hwnd: HWND) {
    let icon = LoadIconW(HINSTANCE(0), IDI_APPLICATION).unwrap_or_default();
    let mut tip = [0u16; 128];
    let t: Vec<u16> = "Isla\0".encode_utf16().collect();
    let len = t.len().min(tip.len());
    tip[..len].copy_from_slice(&t[..len]);

    let nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: icon,
        szTip: tip,
        ..Default::default()
    };
    let _ = Shell_NotifyIconW(NIM_ADD, &nid);
}

unsafe fn remove_tray_icon(hwnd: HWND) {
    let nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    };
    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
}

#[cfg(test)]
mod tests {
    #[test]
    fn tray_menu_ids_distinct() {
        let ids = [
            super::IDM_SHOW,
            super::IDM_PAUSE,
            super::IDM_SETTINGS,
            super::IDM_UPDATE,
            super::IDM_QUIT,
        ];
        for i in 0..ids.len() {
            for j in (i + 1)..ids.len() {
                assert_ne!(ids[i], ids[j], "duplicate menu ID at positions {i} and {j}");
            }
        }
    }
}
