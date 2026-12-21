//! Small things that only Windows itself can do. All direct system calls are in this file.

use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_USE_IMMERSIVE_DARK_MODE, DwmFlush, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
    CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CALCRECT, DT_END_ELLIPSIS, DT_NOPREFIX,
    DT_SINGLELINE, DeleteDC, DeleteObject, DrawTextW, FW_NORMAL, FW_SEMIBOLD, GdiFlush,
    SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, SetThreadExecutionState,
};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CC_ANYCOLOR, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW, GetSystemMetrics, HMENU, IMAGE_ICON,
    LWA_ALPHA, LoadImageW, MB_ICONERROR, MB_SETFOREGROUND, MF_CHECKED, MF_POPUP, MF_SEPARATOR,
    MF_STRING, MSG, MessageBoxW, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON,
    SPI_GETWORKAREA, SW_RESTORE, SetForegroundWindow, SetLayeredWindowAttributes, ShowWindow,
    SystemParametersInfoW, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_APP,
    WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::settings::Place;
use crate::visuals::Rgb;

/// `winresource` gives this number to the icon in the program.
pub const ICON: u16 = 1;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub enum Item<T> {
    Choice {
        label: String,
        checked: bool,
        action: T,
    },
    Group(String, Vec<Item<T>>),
    Line,
}

/// Menus and dialogs need a window of the same thread. This one is never shown.
fn with_owner<T>(action: impl FnOnce(HWND) -> T) -> T {
    // SAFETY: the texts live until the call returns, and the window until the action is over.
    unsafe {
        let owner = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            wide("STATIC").as_ptr(),
            null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        // Without this a menu would stay open after a click somewhere else.
        SetForegroundWindow(owner);
        let result = action(owner);
        DestroyWindow(owner);
        result
    }
}

/// Shows a menu at the mouse and waits for the choice. In a background thread it does not stop the
/// picture.
pub fn choose_from_menu<T: Copy>(items: &[Item<T>]) -> Option<T> {
    let mut actions = Vec::new();
    // SAFETY: every handle is used only between its creation and its destruction, and every text
    // lives until the call that copies it returns.
    let chosen = with_owner(|owner| unsafe {
        let menu = build(items, &mut actions);
        let mut mouse = POINT { x: 0, y: 0 };
        GetCursorPos(&mut mouse);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu, flags, mouse.x, mouse.y, 0, owner, null());
        // This destroys the groups inside too.
        DestroyMenu(menu);
        chosen
    });
    // Numbers start from 1, because 0 means that nothing was chosen.
    let index = usize::try_from(chosen).ok()?.checked_sub(1)?;
    actions.get(index).copied()
}

/// Shows the color dialog of Windows and waits for the choice.
pub fn choose_color(start: Rgb) -> Option<Rgb> {
    // Windows keeps red in the lowest byte.
    let [red, green, blue] = start;
    let mut suggestions = [0x00ff_ffff; 16];
    with_owner(|owner| {
        let mut dialog = CHOOSECOLORW {
            lStructSize: size_of::<CHOOSECOLORW>() as u32,
            hwndOwner: owner,
            rgbResult: u32::from_le_bytes([red, green, blue, 0]),
            lpCustColors: suggestions.as_mut_ptr(),
            Flags: CC_ANYCOLOR | CC_FULLOPEN | CC_RGBINIT,
            ..Default::default()
        };
        // SAFETY: the structure and the 16 suggestions live until the call returns.
        let chosen = unsafe { ChooseColorW(&mut dialog) } != 0;
        let [red, green, blue, _] = dialog.rgbResult.to_le_bytes();
        chosen.then_some([red, green, blue])
    })
}

/// What to do after a click on the icon near the clock.
static TRAY_CLICK: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
static TRAY_WINDOW: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(null_mut());
/// Explorer sends this message when it has started again and has lost all icons.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
const TRAY_MESSAGE: u32 = WM_APP + 1;

/// Shows an icon near the clock. The clicks come from another thread.
pub fn show_tray_icon(click: impl Fn() + Send + Sync + 'static) {
    if TRAY_CLICK.set(Box::new(click)).is_err() {
        return;
    }
    thread::spawn(|| {
        let class = wide("WavlingTray");
        // SAFETY: the texts live as long as the thread, `tray_message` has the right signature, and
        // the message structure is written by Windows before it is read.
        unsafe {
            TASKBAR_CREATED.store(
                RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
                Ordering::Relaxed,
            );
            let module = GetModuleHandleW(null());
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(tray_message),
                hInstance: module,
                lpszClassName: class.as_ptr(),
                ..Default::default()
            });
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class.as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            if window.is_null() {
                return;
            }
            TRAY_WINDOW.store(window, Ordering::Relaxed);
            change_tray_icon(window, NIM_ADD);
            let mut message = MSG::default();
            while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                DispatchMessageW(&message);
            }
        }
    });
}

/// Without this the icon stays near the clock until the mouse touches it.
pub fn hide_tray_icon() {
    let window = TRAY_WINDOW.swap(null_mut(), Ordering::Relaxed);
    if !window.is_null() {
        change_tray_icon(window, NIM_DELETE);
    }
}

fn change_tray_icon(window: HWND, action: u32) {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: TRAY_MESSAGE,
        ..Default::default()
    };
    for (to, from) in data.szTip.iter_mut().zip(wide("Wavling")) {
        *to = from;
    }
    // SAFETY: the icon is a part of this program, and Windows copies the structure.
    unsafe {
        data.hIcon = LoadImageW(
            GetModuleHandleW(null()),
            ICON as usize as *const u16,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            0,
        );
        Shell_NotifyIconW(action, &data);
    }
}

unsafe extern "system" fn tray_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == TRAY_MESSAGE {
        if matches!(lparam as u32, WM_LBUTTONUP | WM_RBUTTONUP)
            && let Some(click) = TRAY_CLICK.get()
        {
            click();
        }
        return 0;
    }
    if message == TASKBAR_CREATED.load(Ordering::Relaxed) && message != 0 {
        change_tray_icon(window, NIM_ADD);
    }
    // SAFETY: these are the values that Windows has just given.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// How much of every pixel is covered by letters.
pub struct Letters {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Draws one line of text with the font of Windows. It has letters of almost every language, or
/// knows another font that has them.
pub fn write_text(text: &str, size: u32, bold: bool, room: u32) -> Option<Letters> {
    // Drawn larger and made smaller, so the letters keep their shape in any size.
    const TIMES: usize = 4;
    let mut text: Vec<u16> = text.encode_utf16().take(500).collect();
    if text.is_empty() {
        return None;
    }
    let weight = if bold { FW_SEMIBOLD } else { FW_NORMAL };
    let flags = DT_SINGLELINE | DT_NOPREFIX;
    // SAFETY: every object is used only between its creation and its destruction. `bits` points to
    // the pixels of `bitmap`, which has 4 bytes for each of them.
    unsafe {
        let context = CreateCompatibleDC(null_mut());
        let font = CreateFontW(
            -((size as usize * TIMES) as i32),
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.into(),
            0,
            0,
            ANTIALIASED_QUALITY.into(),
            0,
            wide("Segoe UI").as_ptr(),
        );
        let old_font = SelectObject(context, font);
        let mut area = RECT::default();
        let length = text.len() as i32;
        DrawTextW(
            context,
            text.as_mut_ptr(),
            length,
            &mut area,
            flags | DT_CALCRECT,
        );
        let width = (area.right as usize).div_ceil(TIMES).min(room as usize);
        let height = (area.bottom as usize).div_ceil(TIMES);
        let (wide_width, wide_height) = (width * TIMES, height * TIMES);

        let format = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: wide_width as i32,
                // A negative height means that the first row is at the top.
                biHeight: -(wide_height as i32),
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(context, &format, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut letters = None;
        if !bitmap.is_null() && !bits.is_null() {
            let old_bitmap = SelectObject(context, bitmap);
            SetBkMode(context, TRANSPARENT as i32);
            SetTextColor(context, 0x00ff_ffff);
            area.right = wide_width as i32;
            area.bottom = wide_height as i32;
            DrawTextW(
                context,
                text.as_mut_ptr(),
                length,
                &mut area,
                flags | DT_END_ELLIPSIS,
            );
            GdiFlush();
            let all = std::slice::from_raw_parts(bits.cast::<[u8; 4]>(), wide_width * wide_height);
            let covered = |pixel: usize| {
                let (x, y) = (pixel % width * TIMES, pixel / width * TIMES);
                let sum: u32 = (0..TIMES * TIMES)
                    .map(|part| (x + part % TIMES, y + part / TIMES))
                    .map(|(x, y)| u32::from(all[y * wide_width + x][1]))
                    .sum();
                (sum / (TIMES * TIMES) as u32) as u8
            };
            letters = Some(Letters {
                width: width as u32,
                height: height as u32,
                pixels: (0..width * height).map(covered).collect(),
            });
            SelectObject(context, old_bitmap);
        }
        DeleteObject(bitmap);
        SelectObject(context, old_font);
        DeleteObject(font);
        DeleteDC(context);
        letters
    }
}

/// Makes the title of an ordinary window dark. It stays light in the first versions of Windows 10.
pub fn make_title_dark(class: &str) {
    let dark: i32 = 1;
    // SAFETY: the text and the number live until the calls return, and Windows checks the handle.
    unsafe {
        let window = FindWindowW(wide(class).as_ptr(), null());
        DwmSetWindowAttribute(
            window,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&raw const dark).cast(),
            size_of_val(&dark) as u32,
        );
    }
}

/// A window that lets clicks through is of a special kind, and Windows does not show it before its
/// opacity is set.
pub fn make_opaque(class: &str) {
    // SAFETY: the text lives until the end, and Windows checks the handle itself.
    unsafe {
        let window = FindWindowW(wide(class).as_ptr(), null());
        SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA);
    }
}

/// The programs that Windows starts after the user signs in.
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn start_command() -> Option<String> {
    Some(format!("\"{}\"", std::env::current_exe().ok()?.display()))
}

/// This copy of the program starts with Windows.
pub fn starts_with_windows() -> bool {
    let mut value = [0_u16; 1024];
    let mut size = size_of_val(&value) as u32;
    // SAFETY: the pointer and the size in bytes describe the same array.
    let error = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(RUN_KEY).as_ptr(),
            wide("Wavling").as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            value.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let text = value.split(|unit| *unit == 0).next().unwrap_or_default();
    error == 0
        && start_command()
            .is_some_and(|command| command.eq_ignore_ascii_case(&String::from_utf16_lossy(text)))
}

pub fn start_with_windows(enabled: bool) {
    let Some(command) = start_command() else {
        return;
    };
    let (key, name, value) = (wide(RUN_KEY), wide("Wavling"), wide(&command));
    // SAFETY: the texts live until the calls return, and the size is in bytes with the final zero.
    unsafe {
        if enabled {
            let size = size_of_val(&value[..]) as u32;
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                value.as_ptr().cast(),
                size,
            );
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr());
        }
    }
}

unsafe fn build<T: Copy>(items: &[Item<T>], actions: &mut Vec<T>) -> HMENU {
    // SAFETY: see `choose_from_menu`.
    unsafe {
        let menu = CreatePopupMenu();
        for item in items {
            match item {
                Item::Choice {
                    label,
                    checked,
                    action,
                } => {
                    actions.push(*action);
                    let state = if *checked { MF_CHECKED } else { 0 };
                    AppendMenuW(menu, MF_STRING | state, actions.len(), wide(label).as_ptr());
                }
                Item::Group(label, items) => {
                    let group = build(items, actions);
                    AppendMenuW(menu, MF_POPUP, group as usize, wide(label).as_ptr());
                }
                Item::Line => {
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                }
            }
        }
        menu
    }
}

/// Makes the menu dark like the widget. Windows has no documented way to do it, but Explorer uses
/// this function with this number since 2018. Without it the menu is just light.
pub fn prefer_dark_menus() {
    const SET_PREFERRED_APP_MODE: usize = 135;
    const FORCE_DARK: i32 = 2;
    // SAFETY: the library is part of Windows and stays loaded, and the function takes one number
    // and returns one number.
    unsafe {
        let library = LoadLibraryExW(
            wide("uxtheme.dll").as_ptr(),
            null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if library.is_null() {
            return;
        }
        if let Some(function) = GetProcAddress(library, SET_PREFERRED_APP_MODE as *const u8) {
            type SetPreferredAppMode = unsafe extern "system" fn(i32) -> i32;
            let function: SetPreferredAppMode = std::mem::transmute(function);
            function(FORCE_DARK);
        }
    }
}

/// Brings the widget that is already open to the front.
pub fn show_existing(class: &str) -> bool {
    // SAFETY: the text lives until the end, and Windows checks the handle itself.
    unsafe {
        let window = FindWindowW(wide(class).as_ptr(), null());
        if window.is_null() {
            return false;
        }
        ShowWindow(window, SW_RESTORE);
        SetForegroundWindow(window);
        true
    }
}

/// The main monitor without the taskbar.
pub fn work_area() -> Option<Place> {
    let mut area = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: for this request Windows writes one RECT.
    let found =
        unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0) } != 0;
    found.then(|| Place {
        x: area.left,
        y: area.top,
        width: (area.right - area.left).unsigned_abs(),
        height: (area.bottom - area.top).unsigned_abs(),
    })
}

/// Sleeps until Windows has put the last picture on the monitor.
pub fn wait_for_monitor() {
    // SAFETY: the call has no conditions. If it fails, the caller has its own limit of speed.
    unsafe { DwmFlush() };
}

/// Asks Windows not to turn off the monitor while nobody touches the mouse.
pub fn keep_display_on(keep: bool) {
    let request = if keep { ES_DISPLAY_REQUIRED } else { 0 };
    // SAFETY: the call only takes flags.
    unsafe { SetThreadExecutionState(ES_CONTINUOUS | request) };
}

pub fn double_click_time() -> Duration {
    // SAFETY: the call has no conditions.
    Duration::from_millis(unsafe { GetDoubleClickTime() }.into())
}

/// Lets a program without its own console print into the one it was started from.
pub fn use_parent_console() {
    // SAFETY: the call has no conditions. It fails when there is no console, which is fine.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

pub fn show_error(message: &str) {
    // SAFETY: both texts live until the call returns.
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(message).as_ptr(),
            wide("Wavling").as_ptr(),
            MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}

/// For example "en-US".
pub fn regional_format() -> Option<String> {
    let mut name = [0; 85]; // LOCALE_NAME_MAX_LENGTH
    // SAFETY: the pointer and the capacity describe the same array.
    let length = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    // The length includes the final zero, and 0 means an error.
    let length = usize::try_from(length).ok()?.checked_sub(1)?;
    String::from_utf16(name.get(0..length)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_text() {
        let write = |text: &str, room: u32| write_text(text, 16, false, room);
        let short = write("Wave", 500).unwrap();
        assert!((25..60).contains(&short.width) && (18..30).contains(&short.height));
        assert_eq!(short.pixels.len(), (short.width * short.height) as usize);
        assert!(short.pixels.iter().any(|pixel| *pixel > 200));
        assert!(write("Волна и 波", 500).unwrap().width > short.width);
        // A long text is cut.
        assert_eq!(write(&"long ".repeat(50), 80).unwrap().width, 80);
        assert!(write("", 80).is_none());
    }
}
