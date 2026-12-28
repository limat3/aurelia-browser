use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowTextLengthW, GetWindowThreadProcessId, HWND_MESSAGE, WM_COPYDATA,
};

const SUBCLASS: usize = 0x4152_4C4B;
const LONGEST_LAUNCH: usize = 128 * 1024;

pub(crate) fn watch() {
    let thread = unsafe { GetCurrentThreadId() };
    let class: Vec<u16> = "Chrome_MessageWindow\0".encode_utf16().collect();
    let mut window: HWND = std::ptr::null_mut();
    let mut watched = false;
    loop {
        window = unsafe {
            FindWindowExW(
                HWND_MESSAGE,
                window,
                class.as_ptr(),
                std::ptr::null(),
            )
        };
        if window.is_null() {
            break;
        }
        let ours = unsafe {
            GetWindowThreadProcessId(window, std::ptr::null_mut()) == thread
                && GetWindowTextLengthW(window) > 0
        };
        if ours {
            watched |= unsafe { SetWindowSubclass(window, Some(read_launch), SUBCLASS, 0) } != 0;
        }
    }
    if !watched {
        log::warn!("settings links from another launch can't open: no window hands them over");
    }
}

unsafe extern "system" fn read_launch(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if message == WM_COPYDATA
        && let Some(copied) = unsafe { (lparam as *const COPYDATASTRUCT).as_ref() }
        && !copied.lpData.is_null()
        && copied.cbData as usize <= LONGEST_LAUNCH
    {
        let bytes = unsafe {
            std::slice::from_raw_parts(copied.lpData.cast::<u8>(), copied.cbData as usize)
        };
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|unit| u16::from_ne_bytes(*unit))
            .collect();
        if let Some(links) = super::app_links(&units) {
            *super::HANDED_OVER.lock() = links;
        }
    }
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}
