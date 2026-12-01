#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Keys(&'static [u16]),
    Guide,
}

#[derive(Clone, Copy, Debug)]
pub enum Line {
    Sep,
    Cmd { en: &'static str, accel: &'static str, act: Act },
}

#[derive(Clone, Copy, Debug)]
pub struct Menu {
    pub en: &'static str,
    pub lines: &'static [Line],
}

impl Menu {
    pub fn title(&self, lang: crate::i18n::Lang) -> &'static str {
        match lang {
            crate::i18n::Lang::En => self.en,
            crate::i18n::Lang::Vi => crate::i18n::menu_vi(self.en).unwrap_or(self.en),
        }
    }
}

impl Line {
    pub fn label(&self, lang: crate::i18n::Lang) -> &'static str {
        match self {
            Line::Sep => "",
            Line::Cmd { en, .. } => match lang {
                crate::i18n::Lang::En => en,
                crate::i18n::Lang::Vi => crate::i18n::menu_vi(en).unwrap_or(en),
            },
        }
    }
}

const C: u16 = 0x11;
const S: u16 = 0x10;
const A: u16 = 0x12;
const W: u16 = 0x5B;
const TAB: u16 = 0x09;
const LEFT: u16 = 0x25;
const UP: u16 = 0x26;
const RIGHT: u16 = 0x27;
const DOWN: u16 = 0x28;
const DEL: u16 = 0x2E;
const ENTER: u16 = 0x0D;
const PGUP: u16 = 0x21;
const PGDN: u16 = 0x22;
const PLUS: u16 = 0xBB;
const MINUS: u16 = 0xBD;
const SLASH: u16 = 0xBF;
const TICK: u16 = 0xC0;
const SPACE: u16 = 0x20;
const F1: u16 = 0x70;
const F2: u16 = 0x71;
const F4: u16 = 0x73;
const F5: u16 = 0x74;
const F11: u16 = 0x7A;
const F12: u16 = 0x7B;

const fn k(en: &'static str, accel: &'static str, keys: &'static [u16]) -> Line {
    Line::Cmd { en, accel, act: Act::Keys(keys) }
}

const UNDO: Line = k("Undo", "Ctrl+Z", &[C, 0x5A]);
const REDO: Line = k("Redo", "Ctrl+Y", &[C, 0x59]);
const CUT: Line = k("Cut", "Ctrl+X", &[C, 0x58]);
const COPY: Line = k("Copy", "Ctrl+C", &[C, 0x43]);
const PASTE: Line = k("Paste", "Ctrl+V", &[C, 0x56]);
const ALL: Line = k("Select All", "Ctrl+A", &[C, 0x41]);
const FIND: Line = k("Find…", "Ctrl+F", &[C, 0x46]);
const ZOOM_IN: Line = k("Zoom In", "Ctrl++", &[C, PLUS]);
const ZOOM_OUT: Line = k("Zoom Out", "Ctrl+-", &[C, MINUS]);
const ZOOM_0: Line = k("Actual Size", "Ctrl+0", &[C, 0x30]);
const FULL: Line = k("Full Screen", "F11", &[F11]);
const BACK: Line = k("Back", "Alt+←", &[A, LEFT]);
const FWD: Line = k("Forward", "Alt+→", &[A, RIGHT]);

const WINDOW: Menu = Menu {
    en: "Window",
    lines: &[
        k("Minimize", "Win+↓", &[W, DOWN]),
        k("Zoom", "Win+↑", &[W, UP]),
        Line::Sep,
        k("Move to Left of Screen", "Win+←", &[W, LEFT]),
        k("Move to Right of Screen", "Win+→", &[W, RIGHT]),
        Line::Sep,
        k("Close Window", "Alt+F4", &[A, F4]),
    ],
};

const HELP: Menu = Menu {
    en: "Help",
    lines: &[
        Line::Cmd { en: "BreezeOS Guide", accel: "", act: Act::Guide },
        Line::Sep,
        k("App Help", "F1", &[F1]),
    ],
};

const GENERIC: &[Menu] = &[
    Menu {
        en: "File",
        lines: &[
            k("New", "Ctrl+N", &[C, 0x4E]),
            k("Open…", "Ctrl+O", &[C, 0x4F]),
            Line::Sep,
            k("Save", "Ctrl+S", &[C, 0x53]),
            k("Close", "Ctrl+W", &[C, 0x57]),
            Line::Sep,
            k("Print…", "Ctrl+P", &[C, 0x50]),
        ],
    },
    Menu { en: "Edit", lines: &[UNDO, REDO, Line::Sep, CUT, COPY, PASTE, ALL, Line::Sep, FIND] },
    Menu { en: "View", lines: &[FULL, Line::Sep, ZOOM_IN, ZOOM_OUT, ZOOM_0] },
    WINDOW,
    HELP,
];

const BROWSER: &[Menu] = &[
    Menu {
        en: "File",
        lines: &[
            k("New Tab", "Ctrl+T", &[C, 0x54]),
            k("New Window", "Ctrl+N", &[C, 0x4E]),
            k("New Incognito Window", "Ctrl+Shift+N", &[C, S, 0x4E]),
            k("Reopen Closed Tab", "Ctrl+Shift+T", &[C, S, 0x54]),
            Line::Sep,
            k("Open File…", "Ctrl+O", &[C, 0x4F]),
            k("Save Page As…", "Ctrl+S", &[C, 0x53]),
            k("Print…", "Ctrl+P", &[C, 0x50]),
            Line::Sep,
            k("Close Tab", "Ctrl+W", &[C, 0x57]),
            k("Close Window", "Ctrl+Shift+W", &[C, S, 0x57]),
        ],
    },
    Menu {
        en: "Edit",
        lines: &[UNDO, REDO, Line::Sep, CUT, COPY, PASTE, k("Paste as Plain Text", "Ctrl+Shift+V", &[C, S, 0x56]), ALL, Line::Sep, FIND],
    },
    Menu {
        en: "View",
        lines: &[
            k("Reload", "Ctrl+R", &[C, 0x52]),
            k("Hard Reload", "Ctrl+Shift+R", &[C, S, 0x52]),
            Line::Sep,
            FULL,
            ZOOM_IN,
            ZOOM_OUT,
            ZOOM_0,
            Line::Sep,
            k("Developer Tools", "Ctrl+Shift+I", &[C, S, 0x49]),
            k("View Source", "Ctrl+U", &[C, 0x55]),
        ],
    },
    Menu {
        en: "History",
        lines: &[
            BACK,
            FWD,
            Line::Sep,
            k("Show History", "Ctrl+H", &[C, 0x48]),
            k("Downloads", "Ctrl+J", &[C, 0x4A]),
            k("Clear Browsing Data…", "Ctrl+Shift+Del", &[C, S, DEL]),
        ],
    },
    Menu {
        en: "Bookmarks",
        lines: &[
            k("Bookmark This Tab", "Ctrl+D", &[C, 0x44]),
            k("Bookmark All Tabs", "Ctrl+Shift+D", &[C, S, 0x44]),
            Line::Sep,
            k("Show Bookmarks Bar", "Ctrl+Shift+B", &[C, S, 0x42]),
            k("Bookmark Manager", "Ctrl+Shift+O", &[C, S, 0x4F]),
        ],
    },
    Menu {
        en: "Tab",
        lines: &[
            k("Next Tab", "Ctrl+Tab", &[C, TAB]),
            k("Previous Tab", "Ctrl+Shift+Tab", &[C, S, TAB]),
            Line::Sep,
            k("Move Tab Left", "Ctrl+Shift+PgUp", &[C, S, PGUP]),
            k("Move Tab Right", "Ctrl+Shift+PgDn", &[C, S, PGDN]),
            Line::Sep,
            k("First Tab", "Ctrl+1", &[C, 0x31]),
            k("Last Tab", "Ctrl+9", &[C, 0x39]),
            Line::Sep,
            k("Close Tab", "Ctrl+W", &[C, 0x57]),
        ],
    },
    WINDOW,
    HELP,
];

const EXPLORER: &[Menu] = &[
    Menu {
        en: "File",
        lines: &[
            k("New Window", "Ctrl+N", &[C, 0x4E]),
            k("New Tab", "Ctrl+T", &[C, 0x54]),
            k("New Folder", "Ctrl+Shift+N", &[C, S, 0x4E]),
            Line::Sep,
            k("Properties", "Alt+Enter", &[A, ENTER]),
            Line::Sep,
            k("Close Tab", "Ctrl+W", &[C, 0x57]),
        ],
    },
    Menu {
        en: "Edit",
        lines: &[
            UNDO,
            REDO,
            Line::Sep,
            CUT,
            COPY,
            PASTE,
            k("Copy as Path", "Ctrl+Shift+C", &[C, S, 0x43]),
            Line::Sep,
            k("Rename", "F2", &[F2]),
            k("Delete", "Del", &[DEL]),
            Line::Sep,
            ALL,
        ],
    },
    Menu {
        en: "View",
        lines: &[
            k("Refresh", "F5", &[F5]),
            Line::Sep,
            k("Large Icons", "Ctrl+Shift+2", &[C, S, 0x32]),
            k("Medium Icons", "Ctrl+Shift+3", &[C, S, 0x33]),
            k("Small Icons", "Ctrl+Shift+4", &[C, S, 0x34]),
            k("List", "Ctrl+Shift+5", &[C, S, 0x35]),
            k("Details", "Ctrl+Shift+6", &[C, S, 0x36]),
            k("Tiles", "Ctrl+Shift+7", &[C, S, 0x37]),
            Line::Sep,
            k("Preview Pane", "Alt+P", &[A, 0x50]),
            k("Details Pane", "Alt+Shift+P", &[A, S, 0x50]),
        ],
    },
    Menu {
        en: "Go",
        lines: &[
            BACK,
            FWD,
            k("Enclosing Folder", "Alt+↑", &[A, UP]),
            Line::Sep,
            k("Address Bar", "Alt+D", &[A, 0x44]),
            k("Search", "Ctrl+E", &[C, 0x45]),
        ],
    },
    WINDOW,
    HELP,
];

const OFFICE: &[Menu] = &[
    Menu {
        en: "File",
        lines: &[
            k("New", "Ctrl+N", &[C, 0x4E]),
            k("Open…", "Ctrl+O", &[C, 0x4F]),
            Line::Sep,
            k("Save", "Ctrl+S", &[C, 0x53]),
            k("Save As…", "F12", &[F12]),
            Line::Sep,
            k("Print…", "Ctrl+P", &[C, 0x50]),
            k("Close", "Ctrl+W", &[C, 0x57]),
        ],
    },
    Menu {
        en: "Edit",
        lines: &[UNDO, REDO, Line::Sep, CUT, COPY, PASTE, ALL, Line::Sep, FIND, k("Replace…", "Ctrl+H", &[C, 0x48])],
    },
    Menu {
        en: "Format",
        lines: &[
            k("Bold", "Ctrl+B", &[C, 0x42]),
            k("Italic", "Ctrl+I", &[C, 0x49]),
            k("Underline", "Ctrl+U", &[C, 0x55]),
            Line::Sep,
            k("Align Left", "Ctrl+L", &[C, 0x4C]),
            k("Center", "Ctrl+E", &[C, 0x45]),
            k("Align Right", "Ctrl+R", &[C, 0x52]),
        ],
    },
    WINDOW,
    HELP,
];

const CODE: &[Menu] = &[
    Menu {
        en: "File",
        lines: &[
            k("New File", "Ctrl+N", &[C, 0x4E]),
            k("New Window", "Ctrl+Shift+N", &[C, S, 0x4E]),
            k("Open File…", "Ctrl+O", &[C, 0x4F]),
            Line::Sep,
            k("Save", "Ctrl+S", &[C, 0x53]),
            k("Save As…", "Ctrl+Shift+S", &[C, S, 0x53]),
            Line::Sep,
            k("Close Editor", "Ctrl+W", &[C, 0x57]),
        ],
    },
    Menu {
        en: "Edit",
        lines: &[
            UNDO,
            REDO,
            Line::Sep,
            CUT,
            COPY,
            PASTE,
            Line::Sep,
            FIND,
            k("Replace…", "Ctrl+H", &[C, 0x48]),
            k("Find in Files…", "Ctrl+Shift+F", &[C, S, 0x46]),
            Line::Sep,
            k("Toggle Comment", "Ctrl+/", &[C, SLASH]),
        ],
    },
    Menu {
        en: "View",
        lines: &[
            k("Command Palette…", "Ctrl+Shift+P", &[C, S, 0x50]),
            k("Quick Open…", "Ctrl+P", &[C, 0x50]),
            Line::Sep,
            k("Explorer", "Ctrl+Shift+E", &[C, S, 0x45]),
            k("Toggle Sidebar", "Ctrl+B", &[C, 0x42]),
            k("Terminal", "Ctrl+`", &[C, TICK]),
            Line::Sep,
            ZOOM_IN,
            ZOOM_OUT,
            FULL,
        ],
    },
    Menu {
        en: "Go",
        lines: &[
            k("Go to Line…", "Ctrl+G", &[C, 0x47]),
            k("Go to Symbol…", "Ctrl+Shift+O", &[C, S, 0x4F]),
            Line::Sep,
            BACK,
            FWD,
        ],
    },
    Menu {
        en: "Run",
        lines: &[
            k("Start Debugging", "F5", &[F5]),
            k("Run Without Debugging", "Ctrl+F5", &[C, F5]),
        ],
    },
    WINDOW,
    HELP,
];

const MUSIC: &[Menu] = &[
    Menu {
        en: "Playback",
        lines: &[
            k("Play / Pause", "Space", &[SPACE]),
            k("Next", "Ctrl+→", &[C, RIGHT]),
            k("Previous", "Ctrl+←", &[C, LEFT]),
            Line::Sep,
            k("Volume Up", "Ctrl+↑", &[C, UP]),
            k("Volume Down", "Ctrl+↓", &[C, DOWN]),
        ],
    },
    Menu { en: "Edit", lines: &[CUT, COPY, PASTE, ALL, Line::Sep, k("Search", "Ctrl+L", &[C, 0x4C])] },
    WINDOW,
    HELP,
];

pub fn exe_of(path: &str) -> String {
    let lower = path.to_lowercase();
    lower.rsplit(['\\', '/']).next().unwrap_or("").to_string()
}

pub fn for_path(path: &str) -> &'static [Menu] {
    match exe_of(path).as_str() {
        "chrome.exe" | "msedge.exe" | "brave.exe" | "firefox.exe" | "opera.exe" | "vivaldi.exe" | "arc.exe" | "zen.exe" | "librewolf.exe" | "thorium.exe" => BROWSER,
        "explorer.exe" => EXPLORER,
        "winword.exe" | "excel.exe" | "powerpnt.exe" | "onenote.exe" => OFFICE,
        "code.exe" | "cursor.exe" | "windsurf.exe" | "code - insiders.exe" | "vscodium.exe" | "antigravity.exe" | "zed.exe" => CODE,
        "spotify.exe" => MUSIC,
        _ => GENERIC,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_follow_the_app() {
        assert_eq!(for_path(r"C:\Program Files\Google\Chrome\Application\chrome.exe")[0].lines.len(), 11);
        assert_eq!(for_path(r"C:\Windows\explorer.exe")[3].en, "Go");
        assert_eq!(for_path(r"C:\Apps\WINWORD.EXE")[2].en, "Format");
        assert_eq!(for_path("shell:AppsFolder\\Something!App")[0].en, "File");
    }

    #[test]
    fn every_profile_ends_with_window_and_help() {
        for exe in ["chrome.exe", "explorer.exe", "winword.exe", "code.exe", "spotify.exe", "notepad.exe"] {
            let m = for_path(exe);
            assert_eq!(m[m.len() - 2].en, "Window");
            assert_eq!(m[m.len() - 1].en, "Help");
            assert!(m.len() <= 12);
            for menu in m {
                assert!(menu.lines.len() <= 20);
                for l in menu.lines {
                    if let Line::Cmd { act: Act::Keys(keys), .. } = l {
                        assert!(!keys.is_empty());
                    }
                }
            }
        }
    }

    #[test]
    fn labels_switch_language() {
        let m = &for_path("brave.exe")[0];
        assert_eq!((m.title(crate::i18n::Lang::En), m.title(crate::i18n::Lang::Vi)), ("File", "Tệp"));
        assert_eq!((m.lines[0].label(crate::i18n::Lang::En), m.lines[0].label(crate::i18n::Lang::Vi)), ("New Tab", "Thẻ mới"));
    }
}
