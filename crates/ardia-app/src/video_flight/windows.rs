use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_RECTSOURCE,
    DWM_TNP_VISIBLE, DWMWA_CLOAK, DWMWA_TRANSITIONS_FORCEDISABLED, DwmFlush, DwmRegisterThumbnail,
    DwmSetWindowAttribute, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC,
    DeleteObject, GetDC, GetMonitorInfoW, HBITMAP, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromRect, ReleaseDC, SRCCOPY, SelectObject,
};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleHandleExW, GetModuleHandleW,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EVENT_OBJECT_SHOW,
    EnumThreadWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetSystemMetrics,
    GetWindow, GetWindowLongPtrW, GetWindowRect, IsWindow, IsWindowVisible, LWA_ALPHA,
    LWA_COLORKEY, MSG, OBJID_WINDOW, PM_REMOVE, PeekMessageW, RegisterClassW, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SPI_GETCLIENTAREAANIMATION,
    SW_SHOWNOACTIVATE, SWP_HIDEWINDOW, SWP_NOMOVE, SWP_NOSIZE, SetLayeredWindowAttributes,
    SetPropW, ShowWindow, SystemParametersInfoW, ULW_OPAQUE, UpdateLayeredWindow, WINDOWPOS,
    WINEVENT_INCONTEXT, WM_DESTROY, WM_NCDESTROY, WM_SHOWWINDOW, WM_STYLECHANGING,
    WM_WINDOWPOSCHANGING, WNDCLASSW, WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WS_THICKFRAME,
};

use super::{Place, Sighting, eased};

const MOVE: f64 = 0.5;
const LONGEST: f64 = 1.6;
const PLACE_WAIT: f64 = 0.22;
const PAGE_WAIT: f64 = 0.35;
const LAND_WAIT: f64 = 0.9;
const HOLD: Duration = Duration::from_secs(1);
const COVER_WAIT: Duration = Duration::from_millis(80);
const KEY: u32 = 0x0003_0201;
const SUBCLASS: usize = 0x4155_5245;
const PAGE_CLASS: &str = "Chrome_WidgetWin_";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    IntoFull,
    OutOfFull,
    IntoPip,
    OutOfPip,
}

struct Picture(HBITMAP);

unsafe impl Send for Picture {}

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.0) };
    }
}

struct Takeoff {
    way: Way,
    window: usize,
    area: Place,
    from: Place,
    picture: Picture,
    covered: SyncSender<()>,
}

enum Order {
    Take(Takeoff),
    Seen(Sighting),
}

static ORDERS: OnceLock<Sender<Order>> = OnceLock::new();
static PAGES_THREAD: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static CAPTURING: Cell<bool> = const { Cell::new(false) };
    static ENTERED: Cell<Option<(HWND, Instant)>> = const { Cell::new(None) };
    static LEFT: Cell<Option<(HWND, Instant)>> = const { Cell::new(None) };
    static LEAVING: Cell<HWND> = const { Cell::new(null_mut()) };
}

pub(super) fn started() -> bool {
    ORDERS.get().is_some()
}

pub(super) fn tell(seen: Sighting) {
    if let Some(orders) = ORDERS.get() {
        let _ = orders.send(Order::Seen(seen));
    }
}

pub(super) fn reduced_motion() -> bool {
    let mut animates: i32 = 1;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&raw mut animates).cast::<c_void>(),
            0,
        )
    };
    animates == 0
}

pub(super) fn start() {
    if started() {
        return;
    }
    let (orders, taken) = channel();
    let flying = std::thread::Builder::new()
        .name("video-flight".into())
        .spawn(move || fly_all(&taken));
    if let Err(problem) = flying {
        log::warn!("videos won't glide into full screen: {problem}");
        return;
    }
    let mut module = null_mut();
    let thread = unsafe { GetCurrentThreadId() };
    let hook = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            window_shown as *const () as *const u16,
            &raw mut module,
        );
        SetWinEventHook(
            EVENT_OBJECT_SHOW,
            EVENT_OBJECT_SHOW,
            module,
            Some(window_shown),
            GetCurrentProcessId(),
            thread,
            WINEVENT_INCONTEXT,
        )
    };
    if hook.is_null() {
        log::warn!("videos won't glide into full screen: Windows refused to report new windows");
        return;
    }
    PAGES_THREAD.store(thread, Ordering::Release);
    let _ = ORDERS.set(orders);
    unsafe { EnumThreadWindows(thread, Some(follow_open), 0) };
}

fn is_page(window: HWND) -> bool {
    let mut name = [0u16; 32];
    let length = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..length.max(0) as usize]).starts_with(PAGE_CLASS)
        && unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as u32 & WS_CHILD == 0
}

fn is_pip(window: HWND) -> bool {
    let (style, extended) = unsafe {
        (
            GetWindowLongPtrW(window, GWL_STYLE) as u32,
            GetWindowLongPtrW(window, GWL_EXSTYLE) as u32,
        )
    };
    extended & WS_EX_TOPMOST != 0
        && style & WS_THICKFRAME != 0
        && unsafe { GetWindow(window, GW_OWNER) }.is_null()
}

unsafe extern "system" fn follow_open(window: HWND, _: LPARAM) -> i32 {
    if is_page(window) {
        unsafe { SetWindowSubclass(window, Some(followed), SUBCLASS, 0) };
    }
    1
}

unsafe extern "system" fn window_shown(
    _: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if object != OBJID_WINDOW || window.is_null() || !is_page(window) {
        return;
    }
    unsafe { SetWindowSubclass(window, Some(followed), SUBCLASS, 0) };
    if is_pip(window) {
        LEAVING.set(null_mut());
    }
    if is_pip(window)
        && !reduced_motion()
        && let Some(place) = place_of(window)
    {
        set_attribute(window, DWMWA_TRANSITIONS_FORCEDISABLED, true);
        cloak(window, true);
        if !take_off(Way::IntoPip, window, desktop(), place) {
            cloak(window, false);
        }
    }
}

unsafe extern "system" fn followed(
    window: HWND,
    message: u32,
    wide: WPARAM,
    long: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    match message {
        WM_WINDOWPOSCHANGING if long != 0 => {
            page_changing(window, unsafe { &mut *(long as *mut WINDOWPOS) });
        }
        WM_STYLECHANGING => ENTERED.set(None),
        WM_SHOWWINDOW if wide == 0 => pip_leaving(window),
        WM_DESTROY => pip_leaving(window),
        WM_NCDESTROY => {
            unsafe { RemoveWindowSubclass(window, Some(followed), id) };
        }
        _ => {}
    }
    unsafe { DefSubclassProc(window, message, wide, long) }
}

fn page_changing(window: HWND, change: &mut WINDOWPOS) {
    if change.flags & SWP_HIDEWINDOW != 0 {
        pip_leaving(window);
        return;
    }
    if change.flags & (SWP_NOMOVE | SWP_NOSIZE) != 0
        || is_pip(window)
        || unsafe { IsWindowVisible(window) } == 0
    {
        return;
    }
    let Some(now) = place_of(window) else {
        return;
    };
    let next = Place {
        x: f64::from(change.x),
        y: f64::from(change.y),
        width: f64::from(change.cx),
        height: f64::from(change.cy),
    };
    let area = monitor_of(now);
    let way = match (fills_a_screen(now), fills_a_screen(next)) {
        (false, true) => Way::IntoFull,
        (true, false) => Way::OutOfFull,
        _ => return,
    };
    let lately = |last: Option<(HWND, Instant)>| {
        last.filter(|(which, since)| *which == window && since.elapsed() < HOLD)
    };
    if way == Way::IntoFull && lately(LEFT.get()).is_some() {
        log::info!("[video] full size again while leaving, let it pass");
        return;
    }
    if way == Way::OutOfFull
        && let Some((_, since)) = lately(ENTERED.get())
    {
        log::info!(
            "[video] kept full screen {} ms in",
            since.elapsed().as_millis()
        );
        change.flags |= SWP_NOMOVE | SWP_NOSIZE;
        return;
    }
    if !reduced_motion() && take_off(way, window, area, now) {
        let now = Some((window, Instant::now()));
        let into = way == Way::IntoFull;
        ENTERED.set(now.filter(|_| into));
        LEFT.set(now.filter(|_| !into));
    }
}

fn pip_leaving(window: HWND) {
    if is_pip(window)
        && unsafe { IsWindowVisible(window) } != 0
        && !reduced_motion()
        && LEAVING.replace(window) != window
        && let Some(place) = place_of(window)
    {
        take_off(Way::OutOfPip, window, desktop(), place);
    }
}

fn take_off(way: Way, window: HWND, area: Place, from: Place) -> bool {
    if CAPTURING.replace(true) {
        return false;
    }
    let sent = ORDERS
        .get()
        .and_then(|orders| {
            let picture = picture_of(area)?;
            let (covered, waiting) = sync_channel(1);
            orders
                .send(Order::Take(Takeoff {
                    way,
                    window: window as usize,
                    area,
                    from,
                    picture,
                    covered,
                }))
                .ok()?;
            let _ = waiting.recv_timeout(COVER_WAIT);
            Some(())
        })
        .is_some();
    CAPTURING.set(false);
    sent
}

fn picture_of(area: Place) -> Option<Picture> {
    unsafe {
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return None;
        }
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, area.width as i32, area.height as i32);
        let drawn = if memory.is_null() || bitmap.is_null() {
            0
        } else {
            let before = SelectObject(memory, bitmap);
            let drawn = BitBlt(
                memory,
                0,
                0,
                area.width as i32,
                area.height as i32,
                screen,
                area.x as i32,
                area.y as i32,
                SRCCOPY,
            );
            SelectObject(memory, before);
            drawn
        };
        DeleteDC(memory);
        ReleaseDC(null_mut(), screen);
        let picture = (!bitmap.is_null()).then(|| Picture(bitmap));
        picture.filter(|_| drawn != 0)
    }
}

fn place_of(window: HWND) -> Option<Place> {
    let mut rect = RECT::default();
    (unsafe { GetWindowRect(window, &raw mut rect) } != 0).then(|| from_rect(rect))
}

fn from_rect(rect: RECT) -> Place {
    Place {
        x: f64::from(rect.left),
        y: f64::from(rect.top),
        width: f64::from(rect.right - rect.left),
        height: f64::from(rect.bottom - rect.top),
    }
}

fn to_rect(place: Place, origin: (f64, f64)) -> RECT {
    let left = place.x - origin.0;
    let top = place.y - origin.1;
    RECT {
        left: left.round() as i32,
        top: top.round() as i32,
        right: (left + place.width).round() as i32,
        bottom: (top + place.height).round() as i32,
    }
}

fn monitor_of(place: Place) -> Place {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let rect = to_rect(place, (0.0, 0.0));
    unsafe {
        let monitor = MonitorFromRect(&raw const rect, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &raw mut info);
    }
    from_rect(info.rcMonitor)
}

fn fills_a_screen(place: Place) -> bool {
    let screen = monitor_of(place);
    let near = |a: f64, b: f64| (a - b).abs() <= 2.0;
    near(place.x, screen.x)
        && near(place.y, screen.y)
        && near(place.width, screen.width)
        && near(place.height, screen.height)
}

fn desktop() -> Place {
    let measure = |which| f64::from(unsafe { GetSystemMetrics(which) });
    Place {
        x: measure(SM_XVIRTUALSCREEN),
        y: measure(SM_YVIRTUALSCREEN),
        width: measure(SM_CXVIRTUALSCREEN),
        height: measure(SM_CYVIRTUALSCREEN),
    }
}

fn cloak(window: HWND, on: bool) {
    set_attribute(window, DWMWA_CLOAK, on);
}

fn set_attribute(window: HWND, attribute: i32, on: bool) {
    let on = i32::from(on);
    unsafe {
        DwmSetWindowAttribute(
            window,
            attribute as u32,
            (&raw const on).cast::<c_void>(),
            size_of::<i32>() as u32,
        )
    };
}

struct Sheet(HWND);

impl Sheet {
    fn new(class: *const u16, area: Place) -> Option<Self> {
        let window = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                class,
                null(),
                WS_POPUP,
                area.x as i32,
                area.y as i32,
                area.width as i32,
                area.height as i32,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        if window.is_null() {
            return None;
        }
        let name: Vec<u16> = "NonRudeHWND".encode_utf16().chain([0]).collect();
        unsafe { SetPropW(window, name.as_ptr(), std::ptr::dangling_mut::<c_void>()) };
        Some(Sheet(window))
    }

    fn draw(&self, picture: &Picture, area: Place) {
        unsafe {
            let memory = CreateCompatibleDC(null_mut());
            let before = SelectObject(memory, picture.0);
            let size = SIZE {
                cx: area.width as i32,
                cy: area.height as i32,
            };
            let start = POINT::default();
            UpdateLayeredWindow(
                self.0,
                null_mut(),
                null(),
                &raw const size,
                memory,
                &raw const start,
                0,
                null(),
                ULW_OPAQUE,
            );
            SelectObject(memory, before);
            DeleteDC(memory);
        }
    }

    fn fade(&self, alpha: f64) {
        unsafe { SetLayeredWindowAttributes(self.0, 0, byte(alpha), LWA_ALPHA) };
    }

    fn show(&self) {
        unsafe { ShowWindow(self.0, SW_SHOWNOACTIVATE) };
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

fn byte(alpha: f64) -> u8 {
    (alpha.clamp(0.0, 1.0) * 255.0).round() as u8
}

struct Live(isize);

impl Live {
    fn new(on: &Sheet, of: HWND) -> Option<Self> {
        let mut thumbnail = 0;
        let made = unsafe { DwmRegisterThumbnail(on.0, of, &raw mut thumbnail) };
        (made >= 0).then_some(Live(thumbnail))
    }

    fn show(&self, from: RECT, to: RECT, alpha: f64) {
        let properties = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION
                | DWM_TNP_RECTSOURCE
                | DWM_TNP_OPACITY
                | DWM_TNP_VISIBLE,
            rcDestination: to,
            rcSource: from,
            opacity: byte(alpha),
            fVisible: 1,
            fSourceClientAreaOnly: 0,
        };
        unsafe { DwmUpdateThumbnailProperties(self.0, &raw const properties) };
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        unsafe { DwmUnregisterThumbnail(self.0) };
    }
}

struct Classes {
    black: Vec<u16>,
    glass: Vec<u16>,
}

unsafe extern "system" fn sheet_procedure(
    window: HWND,
    message: u32,
    wide: WPARAM,
    long: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(window, message, wide, long) }
}

impl Classes {
    fn new() -> Self {
        let class = |name: &str, color: u32| {
            let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
            let class = WNDCLASSW {
                lpfnWndProc: Some(sheet_procedure),
                hInstance: unsafe { GetModuleHandleW(null()) },
                hbrBackground: unsafe { CreateSolidBrush(color) },
                lpszClassName: name.as_ptr(),
                ..Default::default()
            };
            unsafe { RegisterClassW(&raw const class) };
            name
        };
        Classes {
            black: class("AureliaVideoShade", 0),
            glass: class("AureliaVideoGlass", KEY),
        }
    }
}

#[derive(Clone, Copy)]
struct Carried {
    at: Place,
    shade: f64,
}

#[derive(Clone, Copy)]
struct Home {
    place: Place,
    page: Place,
}

struct Flight {
    live: Option<Live>,
    frozen: Live,
    glass: Sheet,
    shade: Sheet,
    still: Sheet,
    way: Way,
    window: HWND,
    area: Place,
    page: Place,
    carried: bool,
    from: Place,
    cut: Place,
    to: Option<Place>,
    goal: Option<Place>,
    live_cut: Option<RECT>,
    live_since: f64,
    began: Instant,
    left: Option<f64>,
    cleared: Option<f64>,
    alone: Option<f64>,
    shade_from: f64,
    last: Carried,
    frames: u32,
    drawn: Instant,
    slowest: Duration,
}

impl Flight {
    fn new(classes: &Classes, taken: &Takeoff, before: Option<Carried>) -> Option<Self> {
        let area = taken.area;
        let still = Sheet::new(classes.glass.as_ptr(), area)?;
        still.draw(&taken.picture, area);
        let shade = Sheet::new(classes.black.as_ptr(), area)?;
        let shade_from = if taken.way == Way::OutOfFull {
            before.map_or(1.0, |b| b.shade)
        } else {
            0.0
        };
        shade.fade(shade_from);
        let glass = Sheet::new(classes.glass.as_ptr(), area)?;
        unsafe { SetLayeredWindowAttributes(glass.0, KEY, 255, LWA_COLORKEY) };
        let frozen = Live::new(&glass, still.0)?;
        let from = before.map_or(taken.from, |b| b.at);
        let window = taken.window as HWND;
        let flight = Flight {
            live: None,
            frozen,
            glass,
            shade,
            still,
            way: taken.way,
            window,
            area,
            page: taken.from,
            carried: before.is_some(),
            from,
            cut: from,
            to: None,
            goal: None,
            live_cut: None,
            live_since: 0.0,
            began: Instant::now(),
            left: None,
            cleared: None,
            alone: None,
            shade_from,
            last: Carried {
                at: from,
                shade: shade_from,
            },
            frames: 0,
            drawn: Instant::now(),
            slowest: Duration::ZERO,
        };
        match taken.way {
            Way::IntoFull => {
                cloak(flight.still.0, false);
                flight.still.show();
                flight.shade.show();
                flight.glass.show();
            }
            Way::OutOfFull | Way::IntoPip | Way::OutOfPip => {
                cloak(flight.still.0, true);
                flight.still.show();
                if taken.way == Way::OutOfFull {
                    flight.shade.show();
                }
                if taken.way != Way::IntoPip {
                    flight.place_frozen(from, 1.0);
                }
                flight.glass.show();
            }
        }
        Some(flight)
    }

    fn origin(&self) -> (f64, f64) {
        (self.area.x, self.area.y)
    }

    fn place_frozen(&self, at: Place, alpha: f64) {
        self.frozen.show(
            to_rect(self.cut, self.origin()),
            to_rect(at, self.origin()),
            alpha,
        );
    }

    fn seconds(&self) -> f64 {
        self.began.elapsed().as_secs_f64()
    }

    fn count_frame(&mut self) {
        self.slowest = self.slowest.max(self.drawn.elapsed());
        self.drawn = Instant::now();
        self.frames += 1;
    }

    fn see(&mut self, seen: Sighting, home: &mut Option<Home>) {
        let now = self.seconds();
        if seen.scale == 0.0 {
            return;
        }
        let on_screen = |place: Place, origin: (f64, f64)| Place {
            x: origin.0 + place.x * seen.scale,
            y: origin.1 + place.y * seen.scale,
            width: place.width * seen.scale,
            height: place.height * seen.scale,
        };
        match self.way {
            Way::IntoFull => {
                if self.left.is_none() {
                    let page = self.page;
                    let place = seen
                        .before
                        .filter(|_| seen.video)
                        .map(|place| on_screen(place, (page.x, page.y)))
                        .filter(|place| {
                            place.x >= page.x - 1.0
                                && place.x + place.width <= page.x + page.width + 1.0
                        })
                        .unwrap_or(page);
                    *home = Some(Home { place, page });
                    if !self.carried {
                        self.from = place;
                        self.cut = place;
                    }
                    self.to = Some(if place == page {
                        self.area
                    } else {
                        self.area.fitting(place)
                    });
                    self.left = Some(now);
                }
                if seen.settled
                    && self.live.is_none()
                    && let Some(to) = self.to
                    && let Some(window) = place_of(self.window)
                {
                    self.go_live(self.window, to_rect(to, (window.x, window.y)), now);
                }
            }
            Way::OutOfFull => {
                if let Some(place) = seen.now
                    && seen.settled
                    && !seen.hidden
                    && !seen.full
                    && place_of(self.window).is_some_and(|window| {
                        home.is_none_or(|home| {
                            home.place != home.page
                                && window.width == home.page.width
                                && window.height == home.page.height
                        })
                    })
                {
                    let place = on_screen(place, client_origin(self.window));
                    if self.left.is_none() {
                        self.leave_full(place, now);
                    }
                    self.goal = Some(place);
                    self.go_live(self.window, to_rect(place, window_origin(self.window)), now);
                }
            }
            Way::IntoPip => {
                if self.left.is_some() || self.alone.is_some() {
                    return;
                }
                if !seen.hidden
                    && let Some(place) = seen.now
                    && let Some(page) = page_window(seen, self.window)
                {
                    self.from = on_screen(place, client_origin(page));
                    self.cut = self.from;
                    self.left = Some(now);
                } else {
                    self.alone = Some(now);
                }
            }
            Way::OutOfPip => {
                if self.left.is_some() || self.alone.is_some() {
                    return;
                }
                if !seen.hidden
                    && !seen.paused
                    && let Some(place) = seen.now
                    && let Some(page) = page_window(seen, self.window)
                {
                    let place = on_screen(place, client_origin(page));
                    self.to = Some(place);
                    self.left = Some(now);
                    self.go_live(page, to_rect(place, window_origin(page)), now);
                } else {
                    self.alone = Some(now);
                }
            }
        }
    }

    fn leave_full(&mut self, to: Place, now: f64) {
        if !self.carried {
            self.cut = self.area.fitting(to);
            self.from = self.cut;
        }
        self.to = Some(to);
        self.left = Some(now);
    }

    fn go_live(&mut self, window: HWND, cut: RECT, now: f64) {
        if self.live.is_none() {
            self.live = Live::new(&self.glass, window);
            self.live_since = now;
        }
        self.live_cut = Some(cut);
    }

    fn step(&mut self, home: Option<Home>) -> bool {
        let now = self.seconds();
        if now > LONGEST {
            return false;
        }
        match self.way {
            Way::IntoFull => {
                let Some(left) = self.left else {
                    return now < PLACE_WAIT;
                };
                let t = (now - left) / MOVE;
                self.fly(t, self.to, 1.0, now);
                self.set_shade(eased(t));
                t < 1.0 || (self.live.is_none() && now < LAND_WAIT)
            }
            Way::OutOfFull => {
                if self.left.is_none()
                    && let Some(home) = home
                {
                    self.leave_full(home.place, now);
                }
                if let (Some(to), Some(goal)) = (self.to, self.goal) {
                    self.to = Some(to.toward(goal, 0.25));
                }
                if self.cleared.is_none() && (window_is_back(self.window) || now > PAGE_WAIT) {
                    self.cleared = Some(now);
                }
                let clearing = self.cleared.map_or(0.0, |at| (now - at) / MOVE);
                let t = self.left.map_or(0.0, |at| (now - at) / MOVE);
                self.set_shade(self.shade_from * (1.0 - eased(clearing)));
                let alpha = if self.left.is_some() {
                    1.0
                } else {
                    1.0 - eased(clearing)
                };
                self.fly(t, self.to, alpha, now);
                clearing < 1.0 || (self.left.is_some() && t < 1.0)
            }
            Way::IntoPip => {
                if unsafe { IsWindow(self.window) } == 0 {
                    return false;
                }
                let Some(place) = place_of(self.window) else {
                    return false;
                };
                if self.left.is_none() && self.alone.is_none() {
                    if now < PLACE_WAIT {
                        return true;
                    }
                    self.alone = Some(now);
                }
                self.go_live(self.window, to_rect(place, (place.x, place.y)), now);
                if self.alone.is_some() {
                    let t = eased((now - self.live_since) / MOVE);
                    self.from = place.scaled(0.8);
                    self.show_live(self.from.toward(place, t), t);
                    return t < 1.0;
                }
                let t = self.left.map_or(1.0, |at| (now - at) / MOVE);
                self.fly(t, Some(place), 1.0, now);
                t < 1.0
            }
            Way::OutOfPip => {
                if let Some(left) = self.left {
                    let t = (now - left) / MOVE;
                    self.fly(t, self.to, 1.0, now);
                    return t < 1.0;
                }
                if self.alone.is_none() && now > PAGE_WAIT {
                    self.alone = Some(now);
                }
                let t = self.alone.map_or(0.0, |at| (now - at) / (MOVE / 2.0));
                let small = self.from.scaled(0.8);
                self.place_frozen(self.from.toward(small, eased(t)), 1.0 - eased(t));
                t < 1.0
            }
        }
    }

    fn fly(&mut self, t: f64, to: Option<Place>, alpha: f64, now: f64) {
        let at = to.map_or(self.from, |to| self.from.toward(to, eased(t)));
        self.last.at = at;
        self.place_frozen(at, alpha);
        if self.live.is_some() {
            self.show_live(at, alpha * eased((now - self.live_since) / 0.15));
        }
    }

    fn show_live(&self, at: Place, alpha: f64) {
        if let (Some(live), Some(cut)) = (&self.live, self.live_cut) {
            live.show(cut, to_rect(at, self.origin()), alpha);
        }
    }

    fn set_shade(&mut self, alpha: f64) {
        self.last.shade = alpha;
        self.shade.fade(alpha);
    }
}

impl Drop for Flight {
    fn drop(&mut self) {
        log::info!(
            "[video] {:?}: {} frames in {} ms, slowest {} ms, place found: {}, live: {}",
            self.way,
            self.frames,
            self.began.elapsed().as_millis(),
            self.slowest.as_millis(),
            self.left.is_some(),
            self.live.is_some(),
        );
        if self.way == Way::IntoPip {
            cloak(self.window, false);
            unsafe {
                DwmFlush();
                DwmFlush();
            }
        }
    }
}

fn client_origin(window: HWND) -> (f64, f64) {
    let mut origin = POINT::default();
    unsafe { ClientToScreen(window, &raw mut origin) };
    (f64::from(origin.x), f64::from(origin.y))
}

fn window_origin(window: HWND) -> (f64, f64) {
    place_of(window).map_or((0.0, 0.0), |place| (place.x, place.y))
}

fn window_is_back(page: HWND) -> bool {
    let covers = |window: HWND| place_of(window).is_none_or(fills_a_screen);
    let owner = unsafe { GetWindow(page, GW_OWNER) };
    !covers(page) && (owner.is_null() || !covers(owner))
}

struct Search {
    width: f64,
    not: HWND,
    found: HWND,
}

unsafe extern "system" fn compare(window: HWND, search: LPARAM) -> i32 {
    let search = unsafe { &mut *(search as *mut Search) };
    if window != search.not
        && unsafe { IsWindowVisible(window) } != 0
        && is_page(window)
        && !is_pip(window)
        && place_of(window).is_some_and(|place| (place.width - search.width).abs() <= 3.0)
    {
        search.found = window;
        return 0;
    }
    1
}

fn page_window(seen: Sighting, not: HWND) -> Option<HWND> {
    let mut search = Search {
        width: seen.page_width * seen.scale,
        not,
        found: null_mut(),
    };
    unsafe {
        EnumThreadWindows(
            PAGES_THREAD.load(Ordering::Acquire),
            Some(compare),
            (&raw mut search) as LPARAM,
        )
    };
    (!search.found.is_null()).then_some(search.found)
}

fn fly_all(orders: &Receiver<Order>) {
    let classes = Classes::new();
    let mut flight: Option<Flight> = None;
    let mut home: Option<Home> = None;
    loop {
        let order = if flight.is_some() {
            orders.try_recv().ok()
        } else {
            match orders.recv() {
                Ok(order) => Some(order),
                Err(_) => return,
            }
        };
        match order {
            Some(Order::Take(taken)) => {
                let before = flight
                    .as_ref()
                    .filter(|old| old.left.is_some() && opposite(old.way, taken.way))
                    .map(|old| old.last);
                let next = Flight::new(&classes, &taken, before);
                unsafe { DwmFlush() };
                let _ = taken.covered.try_send(());
                if next.is_none() && taken.way == Way::IntoPip {
                    cloak(taken.window as HWND, false);
                }
                drop(std::mem::replace(&mut flight, next));
                continue;
            }
            Some(Order::Seen(seen)) => {
                if let Some(flight) = &mut flight {
                    flight.see(seen, &mut home);
                }
                continue;
            }
            None => {}
        }
        if let Some(flying) = &mut flight
            && !flying.step(home)
        {
            if flying.way == Way::OutOfFull {
                home = None;
            }
            flight = None;
        }
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&raw mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
            unsafe { DispatchMessageW(&raw const message) };
        }
        if unsafe { DwmFlush() } < 0 {
            std::thread::sleep(Duration::from_millis(8));
        }
        if let Some(flying) = &mut flight {
            flying.count_frame();
        }
    }
}

fn opposite(one: Way, other: Way) -> bool {
    matches!(
        (one, other),
        (Way::IntoFull, Way::OutOfFull) | (Way::OutOfFull, Way::IntoFull)
    )
}
