use std::path::PathBuf;
use std::ptr::null;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use ardia_theme::wallpaper::{self, WallpaperColors};
use windows_sys::Win32::Foundation::{
    CloseHandle, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, WAIT_FAILED, WAIT_OBJECT_0,
    WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification,
    FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, SetEvent, WaitForMultipleObjects,
};

use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId};

use super::{Blend, parsed};
use crate::coordinator::AppCoordinator;

const PROGRAM: &str = "frameshell.exe";
const FRAME: u32 = 33;
const START_LOOK: u32 = 1000;
const START_LOOKS: u32 = 15;
const WRITE_SETTLE: Duration = Duration::from_millis(40);

struct Handle(HANDLE);

unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

struct FolderChanges(HANDLE);

impl Drop for FolderChanges {
    fn drop(&mut self) {
        unsafe { FindCloseChangeNotification(self.0) };
    }
}

struct Wish {
    on: AtomicBool,
    quitting: AtomicBool,
    changed: Handle,
}

impl Wish {
    fn tell(&self) {
        unsafe { SetEvent(self.changed.0) };
    }
}

static FOLLOWING: Mutex<Option<Arc<Wish>>> = Mutex::new(None);

pub(super) fn follow(app: &AppCoordinator, on: bool) {
    let mut following = FOLLOWING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(wish) = following.as_ref() {
        if wish.on.swap(on, Ordering::AcqRel) != on {
            wish.tell();
        }
        return;
    }
    if !on {
        return;
    }
    let Some(folder) =
        std::env::var_os("APPDATA").map(|folder| PathBuf::from(folder).join("FrameShell"))
    else {
        return;
    };
    if !folder.is_dir() {
        return;
    }
    let changed = unsafe { CreateEventW(null(), 0, 0, null()) };
    if changed.is_null() {
        return;
    }
    let wish = Arc::new(Wish {
        on: AtomicBool::new(true),
        quitting: AtomicBool::new(false),
        changed: Handle(changed),
    });
    let follower = Follower::new(folder, Arc::clone(&wish));
    let recolored = wallpaper::set(follower.wanted());
    let later = app.weak();
    let started = std::thread::Builder::new()
        .name("wallpaper-colors".into())
        .spawn(move || {
            follower.run(&|| {
                if let Some(app) = later.upgrade() {
                    app.show_wallpaper_colors();
                }
            });
        });
    match started {
        Ok(_) => *following = Some(wish),
        Err(problem) => log::warn!("FrameShell's colors aren't followed: {problem}"),
    }
    drop(following);
    if recolored {
        app.show_wallpaper_colors();
    }
}

pub(super) fn stop() {
    let wish = FOLLOWING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(wish) = wish {
        wish.quitting.store(true, Ordering::Release);
        wish.tell();
    }
}

struct Follower {
    folder: PathBuf,
    wish: Arc<Wish>,
    colors: Option<WallpaperColors>,
    program: Option<Handle>,
    looks_left: u32,
}

impl Follower {
    fn new(folder: PathBuf, wish: Arc<Wish>) -> Self {
        let mut follower = Follower {
            folder,
            wish,
            colors: None,
            program: None,
            looks_left: 0,
        };
        follower.read();
        follower
    }

    fn read(&mut self) {
        if let Some(colors) = std::fs::read_to_string(self.folder.join("colors.json"))
            .ok()
            .as_deref()
            .and_then(parsed)
        {
            self.colors = Some(colors);
        }
        if self.program.is_none() {
            self.program = running();
            self.looks_left = START_LOOKS;
        }
    }

    fn wanted(&self) -> Option<WallpaperColors> {
        self.colors
            .filter(|_| self.program.is_some() && self.wish.on.load(Ordering::Acquire))
    }

    fn run(mut self, repaint: &dyn Fn()) {
        let folder: Vec<u16> =
            std::os::windows::ffi::OsStrExt::encode_wide(self.folder.as_os_str())
                .chain([0])
                .collect();
        let changes = unsafe {
            FindFirstChangeNotificationW(
                folder.as_ptr(),
                0,
                FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME,
            )
        };
        if changes == INVALID_HANDLE_VALUE {
            log::warn!("FrameShell's colors aren't followed: its folder can't be watched");
            return;
        }
        let changes = FolderChanges(changes);
        self.read();
        let mut blend: Option<(Blend, Instant)> = None;
        let mut heading = wallpaper::shown();
        loop {
            let wanted = self.wanted();
            if wanted != heading {
                heading = wanted;
                let from = wallpaper::shown().unwrap_or(wallpaper::HOME);
                blend = Some((Blend { from, to: wanted }, Instant::now()));
            }
            if let Some((blending, since)) = &blend {
                let seconds = if crate::video_flight::reduced_motion() {
                    f64::INFINITY
                } else {
                    since.elapsed().as_secs_f64()
                };
                let (shown, done) = blending.at(seconds);
                if wallpaper::set(shown) {
                    repaint();
                }
                if done {
                    blend = None;
                }
            }
            let mut handles = vec![self.wish.changed.0, changes.0];
            handles.extend(self.program.as_ref().map(|program| program.0));
            let looking = self.program.is_none() && self.looks_left > 0;
            let wait = if blend.is_some() {
                FRAME
            } else if looking {
                START_LOOK
            } else {
                INFINITE
            };
            let woke =
                unsafe { WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, wait) };
            if self.wish.quitting.load(Ordering::Acquire) || woke == WAIT_FAILED {
                return;
            }
            if woke == WAIT_OBJECT_0 + 1 {
                unsafe { FindNextChangeNotification(changes.0) };
                std::thread::sleep(WRITE_SETTLE);
                self.read();
            } else if woke == WAIT_OBJECT_0 + 2 {
                self.program = running();
            } else if looking && blend.is_none() && woke == WAIT_TIMEOUT {
                self.looks_left -= 1;
                self.program = running();
            }
        }
    }
}

struct Search {
    candidates: Vec<u32>,
    found: Option<u32>,
}

unsafe extern "system" fn owns_window(window: HWND, search: LPARAM) -> i32 {
    let search = unsafe { &mut *(search as *mut Search) };
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, &raw mut process) };
    if search.candidates.contains(&process) {
        search.found = Some(process);
        return 0;
    }
    1
}

fn running() -> Option<Handle> {
    let mut search = Search {
        candidates: named(PROGRAM),
        found: None,
    };
    if search.candidates.is_empty() {
        return None;
    }
    unsafe { EnumWindows(Some(owns_window), (&raw mut search) as LPARAM) };
    let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, search.found?) };
    (!process.is_null()).then(|| Handle(process))
}

fn named(name: &str) -> Vec<u32> {
    let mut found = Vec::new();
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return found;
    }
    let snapshot = Handle(snapshot);
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut more = unsafe { Process32FirstW(snapshot.0, &raw mut entry) };
    while more != 0 {
        let length = entry
            .szExeFile
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(entry.szExeFile.len());
        if String::from_utf16_lossy(&entry.szExeFile[..length]).eq_ignore_ascii_case(name) {
            found.push(entry.th32ProcessID);
        }
        more = unsafe { Process32NextW(snapshot.0, &raw mut entry) };
    }
    found
}
