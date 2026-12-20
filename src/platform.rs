#[cfg(any(target_os = "android", test))]
pub(crate) mod android_media;
#[cfg(any(target_os = "android", test))]
mod android_open;
pub(crate) mod associations;
pub(crate) mod close_signal;
pub(crate) mod display_sleep;
#[cfg(any(target_os = "ios", test))]
pub(crate) mod document_cache;
pub(crate) mod fonts;
#[cfg(target_os = "ios")]
mod ios_photo_cache;
pub(crate) mod library_path;
pub(crate) mod locale;
#[cfg(target_os = "macos")]
pub(crate) mod mac_access;
#[cfg(target_os = "macos")]
pub(crate) mod mac_open;
#[cfg(any(target_os = "ios", target_os = "android"))]
pub(crate) mod mobile;
#[cfg(any(target_os = "ios", target_os = "android", test))]
mod mobile_display;
pub(crate) mod platform_image;
pub(crate) mod reveal_file;
pub(crate) mod system_memory;
pub(crate) mod trash;
pub(crate) mod worker_priority;

#[cfg(any(target_os = "android", target_os = "ios"))]
pub(crate) mod export_folder;

#[cfg(windows)]
pub(crate) mod windows_viewer {
    use windows::{
        Win32::{
            Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM},
            System::Performance::QueryPerformanceCounter,
            UI::{
                Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
                WindowsAndMessaging::{
                    EnumWindows, GetLastActivePopup, GetPropW, IsIconic, IsWindowVisible,
                    RemovePropW, SW_RESTORE, SetForegroundWindow, SetPropW, ShowWindowAsync,
                    WM_NCDESTROY, WM_SETFOCUS,
                },
            },
        },
        core::{BOOL, PCWSTR, w},
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    #[cfg(not(test))]
    const LAST_FOCUS: PCWSTR = w!("saro.nabi.view.lastFocus");
    #[cfg(test)]
    const LAST_FOCUS: PCWSTR = w!("saro.nabi.view.test.lastFocus");

    fn mark_focused(hwnd: HWND) {
        // The counter is shared by all viewer processes and survives minimization.
        let mut tick = 0;
        unsafe {
            if QueryPerformanceCounter(&mut tick).is_ok() {
                let _ = SetPropW(hwnd, LAST_FOCUS, Some(HANDLE(tick as *mut _)));
            }
        }
    }

    unsafe extern "system" fn track_focus(
        hwnd: HWND,
        message: u32,
        w: WPARAM,
        l: LPARAM,
        id: usize,
        _: usize,
    ) -> LRESULT {
        match message {
            WM_SETFOCUS => mark_focused(hwnd),
            WM_NCDESTROY => unsafe {
                let _ = RemovePropW(hwnd, LAST_FOCUS);
                let _ = RemoveWindowSubclass(hwnd, Some(track_focus), id);
            },
            _ => {}
        }
        unsafe { DefSubclassProc(hwnd, message, w, l) }
    }

    pub fn register(window: &winit::window::Window) {
        if let Ok(handle) = window.window_handle()
            && let RawWindowHandle::Win32(handle) = handle.as_raw()
        {
            register_window(HWND(handle.hwnd.get() as *mut _));
        }
    }

    fn register_window(hwnd: HWND) {
        // Install on the owning thread, before returning control to winit.
        if unsafe { SetWindowSubclass(hwnd, Some(track_focus), 1, 0) }.as_bool() {
            mark_focused(hwnd);
        }
    }

    #[derive(Default)]
    struct Latest {
        hwnd: HWND,
        tick: usize,
    }

    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> BOOL {
        // EnumWindows is synchronous and only this callback borrows the accumulator.
        let latest = unsafe { &mut *(data.0 as *mut Latest) };
        let tick = unsafe { GetPropW(hwnd, LAST_FOCUS) }.0 as usize;
        if tick > latest.tick {
            *latest = Latest { hwnd, tick };
        }
        BOOL(1)
    }

    fn last_window() -> Option<HWND> {
        let mut latest = Latest::default();
        unsafe {
            let _ = EnumWindows(Some(visit), LPARAM((&raw mut latest) as isize));
            let hwnd = latest.hwnd;
            (!hwnd.is_invalid() && !GetPropW(hwnd, LAST_FOCUS).is_invalid()).then_some(hwnd)
        }
    }

    pub fn activate_last() -> bool {
        let Some(hwnd) = last_window() else {
            return false;
        };
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindowAsync(hwnd, SW_RESTORE);
            }
            let popup = GetLastActivePopup(hwnd);
            let target = if IsWindowVisible(popup).as_bool() {
                popup
            } else {
                hwnd
            };
            // Windows may flash the taskbar instead of granting foreground access.
            let _ = SetForegroundWindow(target);
            true
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, SendMessageW, WS_POPUP,
        };

        struct HiddenWindow(HWND);

        impl HiddenWindow {
            fn new() -> Self {
                Self(unsafe {
                    CreateWindowExW(
                        Default::default(),
                        w!("STATIC"),
                        None,
                        WS_POPUP,
                        0,
                        0,
                        1,
                        1,
                        None,
                        None,
                        None,
                        None,
                    )
                    .unwrap()
                })
            }
        }

        impl Drop for HiddenWindow {
            fn drop(&mut self) {
                let _ = unsafe { DestroyWindow(self.0) };
            }
        }

        #[test]
        fn reopening_follows_focus_and_skips_closed_windows() {
            let first = HiddenWindow::new();
            let second = HiddenWindow::new();
            assert_eq!(last_window(), None);
            register_window(first.0);
            assert_eq!(last_window(), Some(first.0));
            register_window(second.0);
            assert_eq!(last_window(), Some(second.0));

            // Exercise the subclass without moving the user's keyboard focus.
            unsafe {
                SendMessageW(first.0, WM_SETFOCUS, None, None);
            }
            assert_eq!(last_window(), Some(first.0));
            drop(first);
            assert_eq!(last_window(), Some(second.0));
            drop(second);
            assert_eq!(last_window(), None);
        }
    }
}
