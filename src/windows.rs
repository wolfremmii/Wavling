//! Small things that only Windows itself can do. All direct system calls are in this file.

use std::ptr::{null, null_mut};
use std::time::Duration;

use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, SetThreadExecutionState,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DestroyMenu, DestroyWindow, FindWindowW,
    GetCursorPos, HMENU, MB_ICONERROR, MB_SETFOREGROUND, MF_CHECKED, MF_POPUP, MF_SEPARATOR,
    MF_STRING, MessageBoxW, SPI_GETWORKAREA, SW_RESTORE, SetForegroundWindow, ShowWindow,
    SystemParametersInfoW, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
    WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::settings::Place;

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

/// Shows a menu at the mouse and waits for the choice. The menu needs a window of the same thread,
/// so in a background thread it does not stop the picture.
pub fn choose_from_menu<T: Copy>(items: &[Item<T>]) -> Option<T> {
    let mut actions = Vec::new();
    // SAFETY: every handle is used only between its creation and its destruction, and every text
    // lives until the call that copies it returns.
    unsafe {
        let class = wide("STATIC");
        let owner = CreateWindowExW(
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
            null_mut(),
            null(),
        );
        let menu = build(items, &mut actions);
        let mut mouse = POINT { x: 0, y: 0 };
        GetCursorPos(&mut mouse);
        // Without this the menu would stay open after a click somewhere else.
        SetForegroundWindow(owner);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu, flags, mouse.x, mouse.y, 0, owner, null());
        // This destroys the groups inside too.
        DestroyMenu(menu);
        DestroyWindow(owner);
        // Numbers start from 1, because 0 means that nothing was chosen.
        let index = usize::try_from(chosen).ok()?.checked_sub(1)?;
        actions.get(index).copied()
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
