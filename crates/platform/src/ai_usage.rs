//! Read-only AI provider quota fetcher & background worker (ported from Muelle, MIT license,
//! extended with multi-account support and per-account filtering).
//!
//! Security & privacy invariants:
//! - Strictly read-only: never refreshes, writes, or modifies any provider's OAuth credentials.
//! - Never logs tokens, credentials, or raw API responses.
//! - Only polls accounts explicitly enabled by the user.

use crate::net::http_request;
use crate::sys;
use nacre_core::ai_usage::{
    parse_antigravity, parse_antigravity_legacy, parse_claude, parse_codex, parse_gemini,
    parse_local_codex, parse_opencode, parse_rfc3339_epoch, parse_zai, Account, AccountReading,
    Provider, UsageState,
};
use nacre_core::notch::json::{self, Json};
use std::env;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const API_TIMEOUT: Duration = Duration::from_secs(6);
const LOCAL_TIMEOUT: Duration = Duration::from_millis(800);
const MAX_AUTH_BYTES: u64 = 256 * 1024;

pub struct Worker {
    pub requests: Sender<Vec<Account>>,
    pub results: Receiver<Vec<AccountReading>>,
}

pub fn spawn_worker(notify: impl Fn() + Send + 'static) -> Worker {
    let (req_tx, req_rx) = mpsc::channel::<Vec<Account>>();
    let (res_tx, res_rx) = mpsc::channel::<Vec<AccountReading>>();
    let _ = std::thread::Builder::new()
        .name("breezeos-ai-usage".into())
        .spawn(move || {
            sys::set_thread_eco_qos();
            while let Ok(mut accounts) = req_rx.recv() {
                // Coalesce burst refresh requests into the latest account list.
                while let Ok(newer) = req_rx.try_recv() {
                    accounts = newer;
                }
                let readings: Vec<AccountReading> = accounts
                    .iter()
                    .filter(|a| a.enabled)
                    .map(fetch_account)
                    .collect();
                if res_tx.send(readings).is_err() {
                    break;
                }
                notify();
            }
        });
    Worker {
        requests: req_tx,
        results: res_rx,
    }
}

pub fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn home_dir() -> Option<PathBuf> {
    env::var_os("USERPROFILE")
        .or_else(|| env::var_os("HOME"))
        .map(PathBuf::from)
}

fn read_json_file(path: &Path) -> Result<Json, UsageState> {
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(UsageState::SignIn),
        Err(_) => return Err(UsageState::Unavailable),
    };
    let mut text = String::new();
    if file.take(MAX_AUTH_BYTES).read_to_string(&mut text).is_err() {
        return Err(UsageState::Unavailable);
    }
    json::parse(&text).ok_or(UsageState::Unavailable)
}

fn ready(account: &Account, windows: Vec<nacre_core::ai_usage::QuotaWindow>) -> AccountReading {
    AccountReading {
        account_id: account.id,
        provider: account.provider,
        label: account.label.clone(),
        state: UsageState::Ready,
        windows,
        fetched_epoch: Some(now_epoch()),
    }
}

pub fn fetch_account(account: &Account) -> AccountReading {
    match account.provider {
        Provider::Antigravity => fetch_antigravity(account),
        Provider::Claude => fetch_claude(account),
        Provider::Codex => fetch_codex(account),
        Provider::GeminiCli => fetch_gemini_cli(account),
        Provider::OpenCode => fetch_opencode(account),
        Provider::Zai => fetch_zai(account),
    }
}

fn hub_files_in(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<(SystemTime, PathBuf)> = fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.starts_with("hub_") && n.ends_with(".json"))
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    files.into_iter().take(8).map(|(_, p)| p).collect()
}

fn query_antigravity_hub(path: &Path) -> Option<Vec<nacre_core::ai_usage::QuotaWindow>> {
    let info = read_json_file(path).ok()?;
    let token = info.get("csrfToken").and_then(Json::as_str)?;
    if token.is_empty() || token.len() > 512 {
        return None;
    }
    let body = r#"{"metadata":{"ideName":"antigravity","extensionName":"antigravity","locale":"en","ideVersion":"unknown"}}"#;
    let headers = [
        ("X-Codeium-Csrf-Token", token),
        ("Connect-Protocol-Version", "1"),
    ];
    for (scheme, port_key) in [("https", "httpsPort"), ("http", "httpPort")] {
        let Some(port) = info
            .get(port_key)
            .and_then(Json::as_f64)
            .map(|p| p as u64)
            .filter(|&p| (1..=65535).contains(&p))
        else {
            continue;
        };
        for method in [
            "RetrieveUserQuotaSummary",
            "GetUserStatus",
            "GetCommandModelConfigs",
        ] {
            let url = format!(
                "{scheme}://127.0.0.1:{port}/exa.language_server_pb.LanguageServerService/{method}"
            );
            let Some((status, resp)) = http_request("POST", &url, &headers, Some(body), true, LOCAL_TIMEOUT) else {
                continue;
            };
            if !(200..300).contains(&status) {
                continue;
            }
            let Some(val) = json::parse(&resp) else {
                continue;
            };
            let windows = if method == "RetrieveUserQuotaSummary" {
                parse_antigravity(&val)
            } else {
                parse_antigravity_legacy(&val)
            };
            if !windows.is_empty() {
                return Some(windows);
            }
        }
    }
    None
}

fn fetch_antigravity(account: &Account) -> AccountReading {
    let src = account.source.trim();
    if let Some(hub_spec) = src.strip_prefix("hub:") {
        if let Ok(index) = hub_spec.trim().parse::<usize>() {
            if let Some(dir) = home_dir().map(|h| h.join(".gemini").join("antigravity").join("daemon")) {
                let hubs = hub_files_in(&dir);
                if let Some(path) = hubs.get(index.saturating_sub(1)) {
                    if let Some(windows) = query_antigravity_hub(path) {
                        return ready(account, windows);
                    }
                }
                return AccountReading::with_state(account, if hubs.is_empty() { UsageState::SignIn } else { UsageState::Unavailable });
            }
        }
    }
    if !src.is_empty() {
        let p = PathBuf::from(src);
        if p.is_file() {
            // Supports either an Antigravity daemon hub_*.json OR a Google OAuth oauth_creds.json file.
            if let Ok(val) = read_json_file(&p) {
                if val.get("csrfToken").is_some() {
                    if let Some(windows) = query_antigravity_hub(&p) {
                        return ready(account, windows);
                    }
                    return AccountReading::with_state(account, UsageState::Unavailable);
                }
                if val.get("access_token").is_some() {
                    return fetch_google_oauth(account, &p);
                }
            }
            return AccountReading::with_state(account, UsageState::Unavailable);
        } else if p.is_dir() {
            let daemon_dir = if p.join("daemon").is_dir() { p.join("daemon") } else { p.clone() };
            for hub in hub_files_in(&daemon_dir) {
                if let Some(windows) = query_antigravity_hub(&hub) {
                    return ready(account, windows);
                }
            }
            let oauth = p.join("oauth_creds.json");
            if oauth.is_file() {
                return fetch_google_oauth(account, &oauth);
            }
            return AccountReading::with_state(account, UsageState::SignIn);
        }
        return AccountReading::with_state(account, UsageState::Unavailable);
    }

    // Default auto-detect: live Antigravity daemon hubs in ~/.gemini/antigravity/daemon
    if let Some(dir) = home_dir().map(|h| h.join(".gemini").join("antigravity").join("daemon")) {
        let hubs = hub_files_in(&dir);
        for hub in &hubs {
            if let Some(windows) = query_antigravity_hub(hub) {
                return ready(account, windows);
            }
        }
        return AccountReading::with_state(account, if hubs.is_empty() { UsageState::SignIn } else { UsageState::Unavailable });
    }
    AccountReading::with_state(account, UsageState::Unavailable)
}

fn fetch_google_oauth(account: &Account, path: &Path) -> AccountReading {
    let auth = match read_json_file(path) {
        Ok(v) => v,
        Err(st) => return AccountReading::with_state(account, st),
    };
    let Some(token) = auth.get("access_token").and_then(Json::as_str).filter(|t| !t.is_empty()) else {
        return AccountReading::with_state(account, UsageState::SignIn);
    };
    if auth
        .get("expiry_date")
        .and_then(Json::as_f64)
        .is_some_and(|ms| (ms / 1000.0) as i64 <= now_epoch())
    {
        return AccountReading::with_state(account, UsageState::SignIn);
    }
    let bearer = format!("Bearer {token}");
    let headers = [("Authorization", bearer.as_str())];
    let Some((st1, body1)) = http_request(
        "POST",
        "https://cloudcode-pa.googleapis.com/v1internal:loadCodeAssist",
        &headers,
        Some(r#"{"metadata":{"ideType":"GEMINI_CLI","pluginType":"GEMINI"}}"#),
        false,
        API_TIMEOUT,
    ) else {
        return AccountReading::with_state(account, UsageState::Unavailable);
    };
    if st1 == 401 || st1 == 403 {
        return AccountReading::with_state(account, UsageState::SignIn);
    }
    if !(200..300).contains(&st1) {
        return AccountReading::with_state(account, UsageState::Unavailable);
    }
    let project_body = json::parse(&body1)
        .and_then(|v| v.get("cloudaicompanionProject").and_then(Json::as_str).map(str::to_string))
        .map_or_else(|| "{}".to_string(), |proj| format!(r#"{{"project":"{}"}}"#, proj.replace('"', "")));
    let Some((st2, body2)) = http_request(
        "POST",
        "https://cloudcode-pa.googleapis.com/v1internal:retrieveUserQuota",
        &headers,
        Some(&project_body),
        false,
        API_TIMEOUT,
    ) else {
        return AccountReading::with_state(account, UsageState::Unavailable);
    };
    if st2 == 401 || st2 == 403 {
        return AccountReading::with_state(account, UsageState::SignIn);
    }
    let Some(val) = json::parse(&body2) else {
        return AccountReading::with_state(account, UsageState::Unavailable);
    };
    let windows = parse_gemini(&val);
    if windows.is_empty() {
        AccountReading::with_state(account, UsageState::Unavailable)
    } else {
        ready(account, windows)
    }
}

fn fetch_gemini_cli(account: &Account) -> AccountReading {
    let path = if !account.source.trim().is_empty() {
        let p = PathBuf::from(account.source.trim());
        if p.is_dir() { p.join("oauth_creds.json") } else { p }
    } else if let Some(dir) = env::var_os("GEMINI_CLI_HOME").map(PathBuf::from) {
        dir.join(".gemini").join("oauth_creds.json")
    } else if let Some(home) = home_dir() {
        home.join(".gemini").join("oauth_creds.json")
    } else {
        return AccountReading::with_state(account, UsageState::Unavailable);
    };
    fetch_google_oauth(account, &path)
}

fn fetch_claude(account: &Account) -> AccountReading {
    let path = if !account.source.trim().is_empty() {
        let p = PathBuf::from(account.source.trim());
        if p.is_dir() { p.join(".credentials.json") } else { p }
    } else if let Some(dir) = env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from) {
        dir.join(".credentials.json")
    } else if let Some(home) = home_dir() {
        home.join(".claude").join(".credentials.json")
    } else {
        return AccountReading::with_state(account, UsageState::Unavailable);
    };
    let creds = match read_json_file(&path) {
        Ok(v) => v,
        Err(st) => return AccountReading::with_state(account, st),
    };
    let Some(token) = creds
        .get("claudeAiOauth")
        .and_then(|o| o.get("accessToken"))
        .and_then(Json::as_str)
        .filter(|t| !t.is_empty())
    else {
        return AccountReading::with_state(account, UsageState::SignIn);
    };
    let bearer = format!("Bearer {token}");
    let headers = [
        ("Authorization", bearer.as_str()),
        ("anthropic-beta", "oauth-2025-04-20"),
        ("Accept", "application/json"),
    ];
    let Some((status, body)) = http_request(
        "GET",
        "https://api.anthropic.com/api/oauth/usage",
        &headers,
        None,
        false,
        API_TIMEOUT,
    ) else {
        return AccountReading::with_state(account, UsageState::Unavailable);
    };
    if status == 401 || status == 403 {
        return AccountReading::with_state(account, UsageState::SignIn);
    }
    if !(200..300).contains(&status) {
        return AccountReading::with_state(account, UsageState::Unavailable);
    }
    let Some(val) = json::parse(&body) else {
        return AccountReading::with_state(account, UsageState::Unavailable);
    };
    let windows = parse_claude(&val);
    if windows.is_empty() {
        AccountReading::with_state(account, UsageState::Unavailable)
    } else {
        ready(account, windows)
    }
}

fn fetch_codex(account: &Account) -> AccountReading {
    let (auth_path, root_dir) = if !account.source.trim().is_empty() {
        let p = PathBuf::from(account.source.trim());
        if p.is_dir() {
            (p.join("auth.json"), Some(p))
        } else {
            let parent = p.parent().map(Path::to_path_buf);
            (p, parent)
        }
    } else if let Some(dir) = env::var_os("CODEX_HOME").map(PathBuf::from) {
        (dir.join("auth.json"), Some(dir))
    } else if let Some(home) = home_dir() {
        let dir = home.join(".codex");
        (dir.join("auth.json"), Some(dir))
    } else {
        return AccountReading::with_state(account, UsageState::SignIn);
    };

    let fallback_local = |fallback_state: UsageState| -> AccountReading {
        if let Some(ref root) = root_dir {
            if let Some((windows, ts)) = scan_local_codex(root) {
                return AccountReading {
                    account_id: account.id,
                    provider: account.provider,
                    label: account.label.clone(),
                    state: UsageState::Ready,
                    windows,
                    fetched_epoch: ts.or_else(|| Some(now_epoch())),
                };
            }
        }
        AccountReading::with_state(account, fallback_state)
    };

    let creds = match read_json_file(&auth_path) {
        Ok(v) => v,
        Err(st) => return fallback_local(st),
    };
    let Some(token) = creds
        .get("tokens")
        .and_then(|t| t.get("access_token"))
        .and_then(Json::as_str)
        .filter(|t| !t.is_empty())
    else {
        return fallback_local(UsageState::SignIn);
    };
    let bearer = format!("Bearer {token}");
    let mut headers = vec![("Authorization", bearer.as_str()), ("Accept", "application/json")];
    let acct_id = creds
        .get("tokens")
        .and_then(|t| t.get("account_id"))
        .and_then(Json::as_str)
        .filter(|s| !s.is_empty());
    if let Some(aid) = acct_id {
        headers.push(("ChatGPT-Account-ID", aid));
    }
    let Some((status, body)) = http_request(
        "GET",
        "https://chatgpt.com/backend-api/wham/usage",
        &headers,
        None,
        false,
        API_TIMEOUT,
    ) else {
        return fallback_local(UsageState::Unavailable);
    };
    if status == 401 || status == 403 {
        return fallback_local(UsageState::SignIn);
    }
    if !(200..300).contains(&status) {
        return fallback_local(UsageState::Unavailable);
    }
    let Some(val) = json::parse(&body) else {
        return fallback_local(UsageState::Unavailable);
    };
    let windows = parse_codex(&val);
    if windows.is_empty() {
        fallback_local(UsageState::Unavailable)
    } else {
        ready(account, windows)
    }
}

fn scan_local_codex(root: &Path) -> Option<(Vec<nacre_core::ai_usage::QuotaWindow>, Option<i64>)> {
    let mut recent = Vec::new();
    let mut pending = vec![root.join("sessions"), root.join("archived_sessions")];
    while let Some(folder) = pending.pop() {
        let Ok(entries) = fs::read_dir(folder) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e == "jsonl") {
                if let Some(m) = entry.metadata().ok().and_then(|md| md.modified().ok()) {
                    recent.push((m, path));
                }
            }
        }
    }
    recent.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in recent.into_iter().take(8) {
        if let Some(found) = scan_codex_rollout(&path) {
            return Some(found);
        }
    }
    None
}

fn scan_codex_rollout(path: &Path) -> Option<(Vec<nacre_core::ai_usage::QuotaWindow>, Option<i64>)> {
    let mut file = fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(256 * 1024))).ok()?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail).ok()?;
    for line in tail.split(|&b| b == b'\n').rev() {
        if !line.windows(13).any(|w| w == b"\"rate_limits\"") {
            continue;
        }
        let Ok(text) = std::str::from_utf8(line) else { continue };
        let Some(rec) = json::parse(text) else { continue };
        if rec.get("payload").and_then(|p| p.get("type")).and_then(Json::as_str) != Some("token_count") {
            continue;
        }
        let Some(limits) = rec.get("payload").and_then(|p| p.get("rate_limits")) else {
            continue;
        };
        let windows = parse_local_codex(limits);
        if !windows.is_empty() {
            let ts = rec.get("timestamp").and_then(Json::as_str).and_then(parse_rfc3339_epoch);
            return Some((windows, ts));
        }
    }
    None
}

fn usable_api_key(key: &str) -> Option<&str> {
    let k = key.trim();
    (!k.is_empty()
        && k != "opencode-oauth-dummy-key"
        && !k.bytes().any(|b| b.is_ascii_whitespace() || b.is_ascii_control()))
    .then_some(k)
}

fn key_from_opencode_json(path: &Path, ids: &[&str]) -> Option<String> {
    let val = read_json_file(path).ok()?;
    for &id in ids {
        if let Some(entry) = val.get(id) {
            if entry.get("type").and_then(Json::as_str).is_some_and(|t| t != "api") {
                continue;
            }
            if let Some(k) = entry.get("key").and_then(Json::as_str).and_then(usable_api_key) {
                return Some(k.to_string());
            }
        }
    }
    None
}

fn opencode_default_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(xdg) = env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()) {
        paths.push(xdg.join("opencode").join("auth.json"));
    } else if let Some(home) = home_dir() {
        paths.push(home.join(".local").join("share").join("opencode").join("auth.json"));
    }
    for var in ["LOCALAPPDATA", "APPDATA"] {
        if let Some(dir) = env::var_os(var).map(PathBuf::from) {
            let p = dir.join("opencode").join("auth.json");
            if !paths.contains(&p) {
                paths.push(p);
            }
        }
    }
    paths
}

fn fetch_opencode(account: &Account) -> AccountReading {
    let src = account.source.trim();
    let token = if !src.is_empty() {
        let p = Path::new(src);
        if p.is_file() {
            key_from_opencode_json(p, &["opencode-go"])
        } else {
            usable_api_key(src).map(str::to_string)
        }
    } else {
        env::var("OPENCODE_API_KEY")
            .ok()
            .as_deref()
            .and_then(usable_api_key)
            .map(str::to_string)
            .or_else(|| {
                opencode_default_paths()
                    .into_iter()
                    .find_map(|p| key_from_opencode_json(&p, &["opencode-go"]))
            })
    };
    let Some(token) = token else {
        return AccountReading::with_state(account, UsageState::SignIn);
    };
    let bearer = format!("Bearer {token}");
    let headers = [("Authorization", bearer.as_str()), ("Accept", "application/json")];
    let Some((status, body)) = http_request(
        "GET",
        "https://opencode.ai/zen/go/v1/usage",
        &headers,
        None,
        false,
        API_TIMEOUT,
    ) else {
        return AccountReading::with_state(account, UsageState::Unavailable);
    };
    if status == 401 {
        return AccountReading::with_state(account, UsageState::SignIn);
    }
    if !(200..300).contains(&status) {
        return AccountReading::with_state(account, UsageState::Unavailable);
    }
    let Some(val) = json::parse(&body) else {
        return AccountReading::with_state(account, UsageState::Unavailable);
    };
    let windows = parse_opencode(&val, now_epoch());
    if windows.is_empty() {
        AccountReading::with_state(account, UsageState::Unavailable)
    } else {
        ready(account, windows)
    }
}

fn fetch_zai(account: &Account) -> AccountReading {
    let src = account.source.trim();
    let token = if !src.is_empty() {
        let p = Path::new(src);
        if p.is_file() {
            key_from_opencode_json(p, &["zai-coding-plan", "zai"])
        } else {
            usable_api_key(src).map(str::to_string)
        }
    } else {
        env::var("ZAI_API_KEY")
            .or_else(|_| env::var("ZHIPU_API_KEY"))
            .ok()
            .as_deref()
            .and_then(usable_api_key)
            .map(str::to_string)
            .or_else(|| {
                opencode_default_paths()
                    .into_iter()
                    .find_map(|p| key_from_opencode_json(&p, &["zai-coding-plan", "zai"]))
            })
    };
    let Some(token) = token else {
        return AccountReading::with_state(account, UsageState::SignIn);
    };
    let headers = [("Authorization", token.as_str()), ("Accept", "application/json")];
    for endpoint in [
        "https://api.z.ai/api/monitor/usage/quota/limit",
        "https://open.bigmodel.cn/api/monitor/usage/quota/limit",
    ] {
        let Some((status, body)) = http_request("GET", endpoint, &headers, None, false, API_TIMEOUT) else {
            continue;
        };
        if status == 401 || status == 403 {
            return AccountReading::with_state(account, UsageState::SignIn);
        }
        if !(200..300).contains(&status) {
            continue;
        }
        if let Some(val) = json::parse(&body) {
            let windows = parse_zai(&val);
            if !windows.is_empty() {
                return ready(account, windows);
            }
        }
    }
    AccountReading::with_state(account, UsageState::Unavailable)
}
