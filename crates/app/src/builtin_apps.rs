//! Independent native companion windows, launched in their own process.
//! The shell's UI thread never polls processes or writes notes.
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    time::Duration,
};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetStockObject, DEFAULT_GUI_FONT, HBRUSH, SYSTEM_FIXED_FONT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    EM_GETFIRSTVISIBLELINE, EM_GETMODIFY, EM_LINESCROLL, EM_SETLIMITTEXT, EM_SETMODIFY,
};
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::*;

const NEW: usize = 101;
const SAVE: usize = 102;
const LIST: usize = 103;
const EDIT: usize = 104;
const RELOAD: usize = 106;
const AUTOSAVE: usize = 1;
const POLL: usize = 2;
const MAX_NOTE: usize = 1_000_000;
const DIRTY: u32 = WM_APP + 230;
thread_local! { static SETTING_TEXT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

struct Window {
    notes: bool,
    list: HWND,
    edit: HWND,
    status: HWND,
    new_button: HWND,
    save_button: HWND,
    reload_button: HWND,
    files: Vec<PathBuf>,
    current: Option<usize>,
    dirty: bool,
    loaded_text: String,
    results: Option<Receiver<String>>,
}

fn notes_dir() -> PathBuf {
    crate::paths::config_dir().join("notes")
}

pub fn run_if_requested() -> bool {
    let args: Vec<String> = std::env::args().collect();
    let notes = args.iter().any(|a| a == "--notes");
    if !notes && !args.iter().any(|a| a == "--activity-monitor") {
        return false;
    }
    if let Err(err) = run(notes) {
        unsafe {
            MessageBoxW(
                None,
                &HSTRING::from(err.to_string()),
                w!("BreezeOS"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    true
}

fn run(notes: bool) -> windows::core::Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let lock_name = HSTRING::from(format!(
            "Local\\BreezeCompanion-{}-{}",
            if notes { "notes" } else { "activity" },
            std::env::var("USERNAME").unwrap_or_default()
        ));
        let lock = windows::Win32::System::Threading::CreateMutexW(None, false, &lock_name)?;
        let already_open =
            windows::Win32::Foundation::GetLastError() == windows::Win32::Foundation::ERROR_ALREADY_EXISTS;
        struct Instance(windows::Win32::Foundation::HANDLE);
        impl Drop for Instance {
            fn drop(&mut self) {
                unsafe {
                    let _ = windows::Win32::Foundation::CloseHandle(self.0);
                }
            }
        }
        let _instance = Instance(lock);
        let class = if notes {
            w!("BreezeNotes")
        } else {
            w!("BreezeActivityMonitor")
        };
        if let Ok(existing) = FindWindowW(class, None) {
            let _ = ShowWindow(existing, SW_RESTORE);
            let _ = SetForegroundWindow(existing);
            return Ok(());
        }
        if already_open {
            return Ok(());
        }
        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: HBRUSH((windows::Win32::Graphics::Gdi::COLOR_WINDOW.0 + 1) as *mut _),
            ..Default::default()
        });
        let mut state = Box::new(Window {
            notes,
            list: HWND::default(),
            edit: HWND::default(),
            status: HWND::default(),
            new_button: HWND::default(),
            save_button: HWND::default(),
            reload_button: HWND::default(),
            files: Vec::new(),
            current: None,
            dirty: false,
            loaded_text: String::new(),
            results: None,
        });
        let title = if notes {
            w!("Breeze Notes")
        } else {
            w!("Activity Monitor — BreezeOS")
        };
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            title,
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            920,
            640,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        struct OwnedWindow(HWND);
        impl Drop for OwnedWindow {
            fn drop(&mut self) {
                unsafe {
                    if IsWindow(Some(self.0)).as_bool() {
                        let _ = DestroyWindow(self.0);
                    }
                }
            }
        }
        let _window = OwnedWindow(hwnd);
        let make = |class, title, style, id| {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                title,
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                1,
                1,
                Some(hwnd),
                Some(HMENU(id as *mut _)),
                Some(instance.into()),
                None,
            )
        };
        state.new_button = make(
            w!("BUTTON"),
            if notes { w!("New note") } else { w!("Task Manager") },
            WS_TABSTOP,
            NEW,
        )?;
        state.save_button = make(w!("BUTTON"), w!("Save"), WS_TABSTOP, SAVE)?;
        state.reload_button = make(w!("BUTTON"), w!("Reload from disk"), WS_TABSTOP, RELOAD)?;
        state.status = make(w!("STATIC"), w!(""), WINDOW_STYLE(0), 105)?;
        state.list = make(
            w!("LISTBOX"),
            w!(""),
            WINDOW_STYLE(LBS_NOTIFY as u32) | WS_VSCROLL | WS_TABSTOP | WS_BORDER,
            LIST,
        )?;
        let mut edit_style = WINDOW_STYLE(ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32 | ES_WANTRETURN as u32)
            | WS_VSCROLL
            | WS_TABSTOP
            | WS_BORDER;
        if !notes {
            edit_style |= WINDOW_STYLE(ES_READONLY as u32) | WS_HSCROLL;
        }
        state.edit = make(w!("EDIT"), w!(""), edit_style, EDIT)?;
        SendMessageW(state.edit, EM_SETLIMITTEXT, Some(WPARAM(MAX_NOTE)), None);
        for h in [
            state.new_button,
            state.save_button,
            state.reload_button,
            state.status,
            state.list,
            state.edit,
        ] {
            let font = GetStockObject(if h == state.edit && !notes {
                SYSTEM_FIXED_FONT
            } else {
                DEFAULT_GUI_FONT
            });
            SendMessageW(h, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
        }
        if notes {
            state.files = std::fs::read_dir(notes_dir())
                .into_iter()
                .flatten()
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "txt"))
                .collect();
            state.files.sort();
            if state.files.is_empty() {
                if let Ok(path) = create_note() {
                    state.files.push(path);
                }
            }
            state.refresh_list();
            if !state.files.is_empty() {
                state.load(0);
            }
        } else {
            let _ = ShowWindow(state.list, SW_HIDE);
            let _ = ShowWindow(state.save_button, SW_HIDE);
            let _ = ShowWindow(state.reload_button, SW_HIDE);
            let (tx, rx) = mpsc::sync_channel(1);
            state.results = Some(rx);
            std::thread::spawn(move || {
                let mut sampler = nacre_platform::activity::Sampler::default();
                loop {
                    let report = match sampler.sample() {
                        Ok(rows) => {
                            let mut report = format!("{} processes   ·   CPU: total machine capacity   ·   Memory: working set\r\n\r\n{:<42} {:>7} {:>8} {:>12}\r\n", rows.len(), "Process", "PID", "CPU %", "Memory MiB");
                            for row in rows {
                                let name: String = row.name.chars().take(40).collect();
                                let cpu = row.cpu.map_or_else(|| "—".into(), |n| format!("{n:.1}"));
                                let memory = row
                                    .memory
                                    .map_or_else(|| "—".into(), |n| format!("{:.1}", n as f64 / 1048576.0));
                                report.push_str(&format!("{name:<42} {:>7} {cpu:>8} {memory:>12}\r\n", row.pid));
                            }
                            report
                        }
                        Err(e) => format!("Unable to read processes: {e}"),
                    };
                    if tx.send(report).is_err() {
                        break;
                    }
                    std::thread::sleep(Duration::from_secs(2));
                }
            });
            SetTimer(Some(hwnd), POLL, 250, None);
            let _ = SetWindowTextW(
                state.status,
                w!("Read-only · Refresh every 2 seconds · — means unavailable or first sample"),
            );
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
        SendMessageW(hwnd, WM_SIZE, None, None);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let mut msg = MSG::default();
        loop {
            let result = GetMessageW(&mut msg, None, 0, 0).0;
            if result == 0 {
                break;
            }
            if result == -1 {
                return Err(windows::core::Error::from_thread());
            }
            if notes && msg.message == WM_KEYDOWN && windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x11) < 0
            {
                let command = match msg.wParam.0 {
                    0x53 => Some(SAVE),
                    0x4e => Some(NEW),
                    _ => None,
                };
                if let Some(command) = command {
                    let _ = PostMessageW(Some(hwnd), WM_COMMAND, WPARAM(command), LPARAM(0));
                    continue;
                }
            }
            if !IsDialogMessageW(hwnd, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    Ok(())
}

impl Window {
    unsafe fn refresh_list(&self) {
        SendMessageW(self.list, LB_RESETCONTENT, None, None);
        for file in &self.files {
            let text = std::fs::read_to_string(file).unwrap_or_default();
            let title: String = text.lines().next().unwrap_or("Untitled").chars().take(32).collect();
            let title = HSTRING::from(if title.is_empty() { "Untitled" } else { &title });
            SendMessageW(self.list, LB_ADDSTRING, None, Some(LPARAM(title.as_ptr() as isize)));
        }
        if let Some(i) = self.current {
            SendMessageW(self.list, LB_SETCURSEL, Some(WPARAM(i)), None);
        }
    }

    unsafe fn load(&mut self, index: usize) {
        let Some(file) = self.files.get(index) else { return };
        match std::fs::read_to_string(file) {
            Ok(text) if text.encode_utf16().count() <= MAX_NOTE => {
                SETTING_TEXT.with(|v| v.set(true));
                let result = SetWindowTextW(self.edit, &HSTRING::from(&text));
                SETTING_TEXT.with(|v| v.set(false));
                if result.is_err() {
                    return;
                }
                self.loaded_text = text;
                self.current = Some(index);
                self.dirty = false;
                SendMessageW(self.edit, EM_SETMODIFY, Some(WPARAM(0)), None);
                SendMessageW(self.list, LB_SETCURSEL, Some(WPARAM(index)), None);
                let _ = SetWindowTextW(self.status, w!("Saved locally · First line is the title"));
            }
            _ => {
                SendMessageW(
                    self.list,
                    LB_SETCURSEL,
                    Some(WPARAM(self.current.unwrap_or(usize::MAX))),
                    None,
                );
                let _ = SetWindowTextW(
                    self.status,
                    w!("Cannot open note (unreadable or larger than 1 million characters)."),
                );
            }
        }
    }

    unsafe fn save(&mut self) -> bool {
        if !self.dirty && SendMessageW(self.edit, EM_GETMODIFY, None, None).0 == 0 {
            return true;
        }
        if self.current.is_none() {
            match create_note() {
                Ok(path) => {
                    self.files.push(path);
                    self.current = Some(self.files.len() - 1);
                }
                Err(e) => {
                    let _ = SetWindowTextW(self.status, &HSTRING::from(format!("Cannot create note: {e}")));
                    return false;
                }
            }
        }
        let Some(file) = self.current.and_then(|i| self.files.get(i)) else {
            return false;
        };
        let len = GetWindowTextLengthW(self.edit).max(0) as usize;
        let mut text = vec![0u16; len + 1];
        let n = GetWindowTextW(self.edit, &mut text).max(0) as usize;
        let text = String::from_utf16_lossy(&text[..n]);
        match save_note_if_unchanged(file, &self.loaded_text, &text) {
            Ok(()) => {
                self.loaded_text = text;
                self.dirty = false;
                SendMessageW(self.edit, EM_SETMODIFY, Some(WPARAM(0)), None);
                self.refresh_list();
                let _ = SetWindowTextW(self.status, w!("Saved locally · First line is the title"));
                true
            }
            Err(e) => {
                let _ = SetWindowTextW(
                    self.status,
                    &HSTRING::from(format!("Save failed: {e}. Your text is still open.")),
                );
                false
            }
        }
    }
}

fn save_note_if_unchanged(path: &std::path::Path, expected: &str, text: &str) -> std::io::Result<()> {
    if std::fs::read_to_string(path)? != expected {
        return Err(std::io::Error::other(
            "This note changed outside Breeze Notes. Copy your text before reopening it.",
        ));
    }
    save_note(path, text)
}

fn save_note(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH};
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = std::fs::File::create(&temp)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    unsafe {
        MoveFileExW(
            &HSTRING::from(temp.as_os_str()),
            &HSTRING::from(path.as_os_str()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    }
    .map_err(std::io::Error::other)
}

fn create_note() -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(notes_dir())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = notes_dir().join(format!("{stamp}.txt"));
    std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
    Ok(path)
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Window;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    // SetWindowText/SendMessage can reenter through WM_COMMAND. Never borrow state on those calls.
    if msg == WM_COMMAND && wp.0 & 0xffff == EDIT && wp.0 >> 16 == EN_CHANGE as usize {
        if !SETTING_TEXT.with(|v| v.get()) {
            let _ = PostMessageW(Some(hwnd), DIRTY, WPARAM(0), LPARAM(0));
        }
        return LRESULT(0);
    }
    // A modal confirmation pumps messages. Do it before borrowing the window state.
    if msg == WM_COMMAND && wp.0 & 0xffff == RELOAD {
        if MessageBoxW(
            Some(hwnd),
            w!("Discard unsaved text and reload the selected note from disk?"),
            w!("Breeze Notes"),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        ) == IDYES
        {
            let state = &mut *ptr;
            if let Some(index) = state.current {
                state.load(index);
            }
        }
        return LRESULT(0);
    }
    // Native child controls synchronously send paint/color/focus messages during updates.
    // Those messages must not create a second mutable reference to Window.
    if !matches!(
        msg,
        DIRTY | WM_SIZE | WM_COMMAND | WM_TIMER | WM_CLOSE | WM_QUERYENDSESSION | WM_NCDESTROY
    ) {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let s = &mut *ptr;
    match msg {
        DIRTY => {
            if s.notes {
                s.dirty = true;
                SetTimer(Some(hwnd), AUTOSAVE, 800, None);
            }
            LRESULT(0)
        }
        WM_SIZE => {
            let mut r = Default::default();
            let _ = GetClientRect(hwnd, &mut r);
            let (width, height) = (r.right.max(400), r.bottom.max(200));
            let _ = MoveWindow(s.new_button, 16, 12, 130, 30, true);
            let _ = MoveWindow(s.save_button, 158, 12, 90, 30, true);
            let _ = MoveWindow(s.reload_button, 260, 12, 140, 30, true);
            let _ = MoveWindow(s.status, 16, height - 30, width - 32, 24, true);
            if s.notes {
                let _ = MoveWindow(s.list, 16, 54, 200, height - 96, true);
            }
            let x = if s.notes { 228 } else { 16 };
            let _ = MoveWindow(s.edit, x, 54, width - x - 16, height - 96, true);
            LRESULT(0)
        }
        WM_COMMAND => {
            match wp.0 & 0xffff {
                NEW if !s.notes => nacre_platform::launch::show("taskmgr.exe", ""),
                NEW if s.save() => match create_note() {
                    Ok(path) => {
                        s.files.push(path);
                        s.refresh_list();
                        s.load(s.files.len() - 1);
                    }
                    Err(e) => {
                        let _ = SetWindowTextW(s.status, &HSTRING::from(format!("Cannot create note: {e}")));
                    }
                },
                SAVE => {
                    s.save();
                }
                LIST if wp.0 >> 16 == LBN_SELCHANGE as usize => {
                    let i = SendMessageW(s.list, LB_GETCURSEL, None, None).0;
                    if i >= 0 && s.save() {
                        s.load(i as usize);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_TIMER if wp.0 == AUTOSAVE => {
            let _ = KillTimer(Some(hwnd), AUTOSAVE);
            s.save();
            LRESULT(0)
        }
        WM_TIMER if wp.0 == POLL => {
            if let Some(text) = s.results.as_ref().and_then(|rx| rx.try_recv().ok()) {
                let line = SendMessageW(s.edit, EM_GETFIRSTVISIBLELINE, None, None).0;
                let _ = SetWindowTextW(s.edit, &HSTRING::from(text));
                SendMessageW(s.edit, EM_LINESCROLL, None, Some(LPARAM(line)));
            }
            LRESULT(0)
        }
        WM_QUERYENDSESSION => LRESULT(isize::from(!s.notes || s.save())),
        WM_CLOSE => {
            if s.notes && !s.save() {
                return LRESULT(0);
            }
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            PostQuitMessage(0);
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notes_replace_atomically_and_preserve_unicode() {
        let dir = std::env::temp_dir().join(format!("breeze-note-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("note.txt");
        save_note(&path, "old").unwrap();
        save_note_if_unchanged(&path, "old", "Ghi chú\r\nTiếng Việt 📝").unwrap();
        assert!(save_note_if_unchanged(&path, "old", "stale edit").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "Ghi chú\r\nTiếng Việt 📝");
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
