use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_DEPTH: usize = 3;
const MAX_FILES: usize = 4000;
const MAX_BYTES: u64 = 16 * 1024 * 1024;

const EXE_ALIASES: &[(&str, &str)] = &[
    ("explorer", "finder"),
    ("calc", "calculator"),
    ("calculatorapp", "calculator"),
    ("notepad", "textedit"),
    ("wordpad", "textedit"),
    ("mspaint", "paint"),
    ("taskmgr", "activitymonitor"),
    ("perfmon", "activitymonitor"),
    ("resmon", "activitymonitor"),
    ("cmd", "terminal"),
    ("powershell", "terminal"),
    ("pwsh", "terminal"),
    ("windowsterminal", "terminal"),
    ("wt", "terminal"),
    ("systemsettings", "settings"),
    ("snippingtool", "screenshot"),
    ("screenclippinghost", "screenshot"),
    ("magnify", "magnifier"),
    ("charmap", "fontbook"),
    ("msinfo32", "systeminformation"),
    ("stikynot", "stickies"),
    ("wmplayer", "music"),
    ("quickassist", "screensharing"),
    ("soundrecorder", "voicememos"),
    ("msedge", "edge"),
    ("code", "vscode"),
    ("codeinsiders", "vscode"),
    ("winword", "word"),
    ("powerpnt", "powerpoint"),
    ("excel", "excel"),
    ("olk", "outlook"),
    ("outlook", "outlook"),
    ("msteams", "teams"),
    ("teams", "teams"),
    ("chrome", "googlechrome"),
    ("brave", "brave"),
    ("firefox", "firefox"),
    ("opera", "opera"),
    ("vivaldi", "vivaldi"),
    ("arc", "arc"),
    ("zen", "zen"),
    ("discord", "discord"),
    ("spotify", "spotify"),
    ("steam", "steam"),
    ("steamwebhelper", "steam"),
    ("epicgameslauncher", "epicgames"),
    ("telegram", "telegram"),
    ("whatsapp", "whatsapp"),
    ("zalo", "zalo"),
    ("slack", "slack"),
    ("zoom", "zoom"),
    ("obs64", "obs"),
    ("obs32", "obs"),
    ("vlc", "vlc"),
    ("capcut", "capcut"),
    ("chatgpt", "chatgpt"),
    ("claude", "claude"),
    ("notion", "notion"),
    ("obsidian", "obsidian"),
    ("figma", "figma"),
    ("photoshop", "photoshop"),
    ("illustrator", "illustrator"),
    ("premiere", "premierepro"),
    ("afterfx", "aftereffects"),
    ("blender", "blender"),
    ("gimp", "gimp"),
    ("audacity", "audacity"),
    ("fl64", "flstudio2025"),
    ("abletonlive12suite", "abletonlive12suite"),
    ("cubase15", "cubase15"),
    ("sublimetext", "sublimetext"),
    ("7zfm", "archiveutility"),
    ("winrar", "archiveutility"),
    ("qbittorrent", "transmission"),
    ("protonvpn", "protonvpn"),
    ("mbam", "malwarebytes"),
];

const UWP_ALIASES: &[(&str, &str)] = &[
    ("windowscalculator", "calculator"),
    ("windowsalarms", "clock"),
    ("windowslive.mail", "mail"),
    ("windowslive.calendar", "calendar"),
    ("windowsmaps", "maps"),
    ("windows.photos", "photos"),
    ("zunemusic", "music"),
    ("applemusic", "music"),
    ("zunevideo", "tv"),
    ("bingweather", "weather"),
    ("bingnews", "news"),
    ("windowsstore", "appstore"),
    ("windowssoundrecorder", "voicememos"),
    ("getstarted", "tips"),
    ("windowscamera", "photobooth"),
    ("stickynotes", "stickies"),
    ("yourphone", "iphonemirroring"),
    ("windowsterminal", "terminal"),
    ("windowsnotepad", "textedit"),
    ("immersivecontrolpanel", "settings"),
    ("screensketch", "screenshot"),
    ("todos", "reminders"),
    ("people", "contacts"),
    ("xboxapp", "games"),
    ("gamingapp", "games"),
    ("spotifyab", "spotify"),
    ("whatsapp", "whatsapp"),
    ("openai.chatgpt", "chatgpt"),
    ("claude", "claude"),
];

const SPECIAL: &[(&str, &[&str])] = &[
    ("breezeos:launchpad", &["launchpad", "apps"]),
    ("abra:launchpad", &["launchpad", "apps"]),
    ("breezeos:notes", &["notes"]),
    ("breezeos:activity-monitor", &["activitymonitor"]),
    ("breezeos:settings", &["settings", "systemsettings"]),
];

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

#[derive(Default)]
struct State {
    enabled: bool,
    tahoe: bool,
    dirs: Vec<PathBuf>,
    index: HashMap<String, PathBuf>,
    cache: HashMap<String, Option<String>>,
    native_only: HashSet<String>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(State::default))
}

fn scan_flat(dir: &Path, out: &mut HashMap<String, PathBuf>, seen: &mut usize) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        *seen += 1;
        if *seen > MAX_FILES {
            return;
        }
        let Ok(md) = std::fs::symlink_metadata(e.path()) else { continue };
        if md.file_type().is_symlink() || !md.is_file() || md.len() > MAX_BYTES {
            continue;
        }
        let p = e.path();
        if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")) {
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                let k = norm(stem);
                if !k.is_empty() {
                    out.entry(k).or_insert(p);
                }
            }
        }
    }
}

fn scan_tree(roots: &[PathBuf], tahoe: bool) -> HashMap<String, PathBuf> {
    let mut out: HashMap<String, PathBuf> = HashMap::new();
    let mut seen = 0usize;
    // 1. Loose PNGs placed directly in user/bundled root win first.
    for root in roots {
        if root.is_dir() {
            scan_flat(root, &mut out, &mut seen);
        }
    }
    // 2. WacOS themed packs in priority order: extra -> tahoe/tahoe-macosicons -> sequoia (or sequoia first).
    let subs: &[&str] = if tahoe {
        &["extra", "tahoe", "tahoe-macosicons", "sequoia"]
    } else {
        &["extra", "sequoia", "tahoe", "tahoe-macosicons"]
    };
    for sub in subs {
        for root in roots {
            let d = root.join(sub);
            if d.is_dir() {
                scan_flat(&d, &mut out, &mut seen);
            }
        }
    }
    // 3. Any other custom subdirectories up to MAX_DEPTH.
    for root in roots {
        if !root.is_dir() {
            continue;
        }
        let mut level = vec![root.clone()];
        for _ in 0..MAX_DEPTH {
            let mut next = Vec::new();
            for d in level {
                let Ok(rd) = std::fs::read_dir(&d) else { continue };
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                        if !subs.iter().any(|s| s.eq_ignore_ascii_case(name)) && !name.eq_ignore_ascii_case("api-cache") {
                            scan_flat(&p, &mut out, &mut seen);
                        }
                        next.push(p);
                    }
                }
            }
            level = next;
        }
    }
    out
}

pub fn bundled_dirs(primary: &Path) -> Vec<PathBuf> {
    let mut v = vec![primary.to_path_buf()];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p1 = dir.join("iconpack");
            if !v.contains(&p1) {
                v.push(p1);
            }
            // Dev build fallback: target/{debug,release,fast}/breezeos.exe -> ../../assets/iconpack
            if let Some(ws) = dir.parent().and_then(|p| p.parent()) {
                let p2 = ws.join("assets").join("iconpack");
                if !v.contains(&p2) {
                    v.push(p2);
                }
            }
        }
    }
    v
}

pub fn configure(dir: &Path, enabled: bool) {
    configure_pack(dir, enabled, true);
}

pub fn configure_pack(dir: &Path, enabled: bool, tahoe: bool) {
    let roots = bundled_dirs(dir);
    with(|s| {
        if s.dirs != roots || s.tahoe != tahoe {
            s.index = scan_tree(&roots, tahoe);
            s.dirs = roots;
            s.tahoe = tahoe;
            s.cache.clear();
        }
        if s.enabled != enabled {
            s.enabled = enabled;
            s.cache.clear();
        }
    });
}

pub fn set_native_list(apps: &[String]) {
    with(|s| {
        s.native_only = apps.iter().map(|a| a.to_lowercase()).collect();
        s.cache.clear();
    });
}

pub fn set_use_native(app: &str, on: bool) {
    let k = app.split('?').next().unwrap_or(app).replace('/', "\\").to_lowercase();
    with(|s| {
        if on {
            s.native_only.insert(k);
        } else {
            s.native_only.remove(&k);
        }
        s.cache.clear();
    });
}

pub fn uses_native(app: &str) -> bool {
    let k = app.split('?').next().unwrap_or(app).replace('/', "\\").to_lowercase();
    with(|s| s.native_only.contains(&k))
}

pub fn count() -> usize {
    with(|s| s.index.len())
}

fn exe_stem(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path).to_lowercase();
    file.strip_suffix(".exe").unwrap_or(&file).to_string()
}

fn resolve(s: &State, app: &str) -> Option<String> {
    let raw = app.split('?').next().unwrap_or(app);
    let path = raw.replace('/', "\\").to_lowercase();
    if s.native_only.contains(&path) {
        return None;
    }
    if let Some((_, keys)) = SPECIAL.iter().find(|(k, _)| *k == path) {
        for k in *keys {
            if let Some(p) = s.index.get(*k) {
                return Some(p.to_string_lossy().to_string());
            }
        }
        return None;
    }
    if let Some(rest) = path.strip_prefix("shell:appsfolder\\") {
        let want = UWP_ALIASES.iter().find(|(tok, _)| rest.contains(tok))?.1;
        return s.index.get(want).map(|p| p.to_string_lossy().to_string());
    }
    if path.starts_with("shell:") {
        return None;
    }
    // Companion sub-modes launched via breezeos.exe --notes / --activity-monitor
    if path.contains("breezeos.exe") {
        if app.contains("--notes") {
            return s.index.get("notes").map(|p| p.to_string_lossy().to_string());
        }
        if app.contains("--activity-monitor") {
            return s.index.get("activitymonitor").map(|p| p.to_string_lossy().to_string());
        }
    }
    let stem = norm(&exe_stem(&path));
    if stem.is_empty() {
        return None;
    }
    // WacOS rule: chrome.exe only maps to Google Chrome when inside a \google\ folder (not Chromium/Ungoogled forks).
    if stem == "chrome" && !path.contains("\\google\\") {
        return None;
    }
    if let Some((_, alias)) = EXE_ALIASES.iter().find(|(e, _)| *e == stem) {
        if let Some(p) = s.index.get(*alias) {
            return Some(p.to_string_lossy().to_string());
        }
    }
    // Direct pack match for known named apps in extra/tahoe/sequoia (e.g. Discord.png, Spotify.png, Firefox.png)
    s.index.get(&stem).map(|p| p.to_string_lossy().to_string())
}

pub fn has_pack_icon(app: &str) -> bool {
    with(|s| {
        if s.index.is_empty() {
            return false;
        }
        let mut tmp = State {
            enabled: true,
            tahoe: s.tahoe,
            dirs: Vec::new(),
            index: s.index.clone(),
            cache: HashMap::new(),
            native_only: HashSet::new(),
        };
        let r = resolve(&tmp, app).is_some();
        tmp.index.clear();
        r
    })
}

pub fn lookup(app: &str) -> Option<String> {
    with(|s| {
        if !s.enabled || s.index.is_empty() {
            return None;
        }
        let k = app.to_lowercase();
        if let Some(hit) = s.cache.get(&k) {
            return hit.clone();
        }
        let r = resolve(s, app);
        if s.cache.len() > 512 {
            s.cache.clear();
        }
        s.cache.insert(k, r.clone());
        r
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_with(names: &[&str]) -> State {
        let mut s = State { enabled: true, ..Default::default() };
        for n in names {
            s.index.insert(norm(n), PathBuf::from(format!("C:\\pack\\{n}.png")));
        }
        s
    }

    #[test]
    fn exe_uwp_and_builtin_apps_map_to_matching_icons() {
        let s = state_with(&["Finder", "Calculator", "Terminal", "Mail", "Launchpad", "Notes", "Activity Monitor", "Google Chrome", "Discord"]);
        assert!(resolve(&s, "C:\\Windows\\explorer.exe").unwrap().ends_with("Finder.png"));
        assert!(resolve(&s, "C:\\Windows\\System32\\calc.exe").unwrap().ends_with("Calculator.png"));
        assert!(resolve(&s, "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App").unwrap().ends_with("Calculator.png"));
        assert!(resolve(&s, "shell:AppsFolder\\microsoft.windowscommunicationsapps_8wekyb3d8bbwe!microsoft.windowslive.mail").unwrap().ends_with("Mail.png"));
        assert!(resolve(&s, "breezeos:launchpad").unwrap().ends_with("Launchpad.png"));
        assert!(resolve(&s, "breezeos:notes").unwrap().ends_with("Notes.png"));
        assert!(resolve(&s, "breezeos:activity-monitor").unwrap().ends_with("Activity Monitor.png"));
        assert!(resolve(&s, "C:\\Users\\App\\Discord.exe").unwrap().ends_with("Discord.png"));
    }

    #[test]
    fn chrome_requires_google_folder_and_native_opt_out_works() {
        let mut s = state_with(&["Google Chrome", "Discord"]);
        assert!(resolve(&s, "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe").unwrap().ends_with("Google Chrome.png"));
        assert!(resolve(&s, "C:\\Program Files\\Ungoogled\\chrome.exe").is_none());
        s.native_only.insert("c:\\users\\app\\discord.exe".to_string());
        assert!(resolve(&s, "C:\\Users\\App\\Discord.exe").is_none());
    }

    #[test]
    fn missing_icon_in_pack_gives_none() {
        let s = state_with(&["Finder"]);
        assert!(resolve(&s, "C:\\Windows\\System32\\calc.exe").is_none());
    }
}
