//! AI provider token/quota tracking model, multi-account config, and JSON parsers
//! (quota endpoints & response parsing ported from Muelle, MIT license, extended with
//! per-account enable/disable toggles and multi-account support).

use crate::notch::json::Json;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Provider {
    Antigravity,
    Claude,
    Codex,
    GeminiCli,
    OpenCode,
    Zai,
}

impl Provider {
    pub const ALL: [Provider; 6] = [
        Provider::Antigravity,
        Provider::Claude,
        Provider::Codex,
        Provider::GeminiCli,
        Provider::OpenCode,
        Provider::Zai,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Provider::Antigravity => "antigravity",
            Provider::Claude => "claude",
            Provider::Codex => "codex",
            Provider::GeminiCli => "gemini",
            Provider::OpenCode => "opencode",
            Provider::Zai => "zai",
        }
    }

    pub fn parse(s: &str) -> Option<Provider> {
        match s.trim().to_ascii_lowercase().as_str() {
            "antigravity" | "agy" => Some(Provider::Antigravity),
            "claude" => Some(Provider::Claude),
            "codex" | "chatgpt" | "openai" => Some(Provider::Codex),
            "gemini" | "gemini_cli" | "geminicli" => Some(Provider::GeminiCli),
            "opencode" | "opencode_go" => Some(Provider::OpenCode),
            "zai" | "glm" | "z.ai" => Some(Provider::Zai),
            _ => None,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Provider::Antigravity => "Antigravity (AGY)",
            Provider::Claude => "Claude",
            Provider::Codex => "ChatGPT / Codex",
            Provider::GeminiCli => "Gemini CLI",
            Provider::OpenCode => "OpenCode Go",
            Provider::Zai => "Z.ai GLM",
        }
    }

    pub fn short_name(self) -> &'static str {
        match self {
            Provider::Antigravity => "AGY",
            Provider::Claude => "Claude",
            Provider::Codex => "Codex",
            Provider::GeminiCli => "Gemini",
            Provider::OpenCode => "OpenCode",
            Provider::Zai => "Z.ai",
        }
    }

    pub fn accent(self) -> [u8; 3] {
        match self {
            Provider::Antigravity => [66, 133, 244],
            Provider::Claude => [217, 119, 87],
            Provider::Codex => [16, 163, 127],
            Provider::GeminiCli => [146, 112, 246],
            Provider::OpenCode => [56, 189, 248],
            Provider::Zai => [250, 204, 21],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub id: u32,
    pub provider: Provider,
    pub label: String,
    pub enabled: bool,
    /// Optional custom credentials file, profile directory, API key, or `hub:<N>` for Antigravity.
    /// Empty string means auto-detect from the provider's default location.
    pub source: String,
}

impl Account {
    pub fn source_hint(&self) -> String {
        let s = self.source.trim();
        if s.is_empty() {
            return "Auto".to_string();
        }
        if let Some(n) = s.strip_prefix("hub:") {
            return format!("Hub #{n}");
        }
        std::path::Path::new(s)
            .file_name()
            .and_then(|f| f.to_str())
            .filter(|f| !f.is_empty())
            .map(|f| f.to_string())
            .unwrap_or_else(|| {
                if s.len() > 14 {
                    format!("{}…", &s[..10])
                } else {
                    s.to_string()
                }
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Accounts {
    pub items: Vec<Account>,
    next_id: u32,
}

impl Default for Accounts {
    fn default() -> Self {
        Self {
            items: vec![
                Account {
                    id: 1,
                    provider: Provider::Antigravity,
                    label: "Antigravity".to_string(),
                    enabled: true,
                    source: String::new(),
                },
                Account {
                    id: 2,
                    provider: Provider::Claude,
                    label: "Claude".to_string(),
                    enabled: true,
                    source: String::new(),
                },
                Account {
                    id: 3,
                    provider: Provider::Codex,
                    label: "ChatGPT / Codex".to_string(),
                    enabled: true,
                    source: String::new(),
                },
                Account {
                    id: 4,
                    provider: Provider::GeminiCli,
                    label: "Gemini CLI".to_string(),
                    enabled: false,
                    source: String::new(),
                },
                Account {
                    id: 5,
                    provider: Provider::OpenCode,
                    label: "OpenCode Go".to_string(),
                    enabled: false,
                    source: String::new(),
                },
                Account {
                    id: 6,
                    provider: Provider::Zai,
                    label: "Z.ai GLM".to_string(),
                    enabled: false,
                    source: String::new(),
                },
            ],
            next_id: 7,
        }
    }
}

fn sanitize_field(s: &str) -> String {
    s.chars()
        .filter(|&c| !c.is_control() && c != '\t')
        .collect::<String>()
        .trim()
        .to_string()
}

impl Accounts {
    pub fn enabled(&self) -> Vec<Account> {
        self.items.iter().filter(|a| a.enabled).cloned().collect()
    }

    pub fn add(&mut self, provider: Provider, label: Option<String>, source: String) -> u32 {
        let count = self.items.iter().filter(|a| a.provider == provider).count();
        let label = label
            .map(|l| sanitize_field(&l))
            .filter(|l| !l.is_empty())
            .unwrap_or_else(|| {
                if count == 0 {
                    provider.title().to_string()
                } else {
                    format!("{} #{}", provider.short_name(), count + 1)
                }
            });
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(Account {
            id,
            provider,
            label,
            enabled: true,
            source: sanitize_field(&source),
        });
        id
    }

    pub fn toggle(&mut self, id: u32) -> bool {
        if let Some(a) = self.items.iter_mut().find(|a| a.id == id) {
            a.enabled = !a.enabled;
            return true;
        }
        false
    }

    pub fn set_source(&mut self, id: u32, source: &str) -> bool {
        if let Some(a) = self.items.iter_mut().find(|a| a.id == id) {
            a.source = sanitize_field(source);
            return true;
        }
        false
    }

    pub fn set_label(&mut self, id: u32, label: &str) -> bool {
        let clean = sanitize_field(label);
        if clean.is_empty() {
            return false;
        }
        if let Some(a) = self.items.iter_mut().find(|a| a.id == id) {
            a.label = clean;
            return true;
        }
        false
    }

    pub fn remove(&mut self, id: u32) -> bool {
        let before = self.items.len();
        self.items.retain(|a| a.id != id);
        self.items.len() != before
    }

    pub fn serialize(&self) -> String {
        let mut out = String::from("# BreezeOS AI Token accounts (id\\tprovider\\tenabled\\tlabel\\tsource)\n");
        for a in &self.items {
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\n",
                a.id,
                a.provider.key(),
                if a.enabled { 1 } else { 0 },
                sanitize_field(&a.label),
                sanitize_field(&a.source),
            ));
        }
        out
    }

    pub fn parse(src: &str) -> Self {
        let mut items = Vec::new();
        let mut max_id = 0u32;
        for line in src.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.splitn(5, '\t');
            let Some(id) = parts.next().and_then(|s| s.parse::<u32>().ok()).filter(|&n| n > 0) else {
                continue;
            };
            let Some(provider) = parts.next().and_then(Provider::parse) else {
                continue;
            };
            let enabled = parts.next().is_some_and(|s| s == "1" || s.eq_ignore_ascii_case("true"));
            let label = parts
                .next()
                .map(sanitize_field)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| provider.title().to_string());
            let source = parts.next().map(sanitize_field).unwrap_or_default();
            if items.iter().any(|a: &Account| a.id == id) {
                continue;
            }
            max_id = max_id.max(id);
            items.push(Account {
                id,
                provider,
                label,
                enabled,
                source,
            });
        }
        if items.is_empty() {
            return Self::default();
        }
        Self {
            items,
            next_id: max_id + 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsageState {
    Loading,
    Ready,
    SignIn,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuotaWindow {
    pub label: Option<String>,
    pub minutes: i64,
    pub used_percent: u8,
    pub reset_epoch: Option<i64>,
}

impl QuotaWindow {
    pub fn title(&self) -> String {
        if let Some(lbl) = &self.label {
            return lbl.clone();
        }
        if self.minutes <= 0 {
            return "Quota".to_string();
        }
        if self.minutes % (24 * 60) == 0 {
            format!("{}d", self.minutes / (24 * 60))
        } else if self.minutes % 60 == 0 {
            format!("{}h", self.minutes / 60)
        } else {
            format!("{}m", self.minutes)
        }
    }

    pub fn reset_countdown(&self, now_epoch: i64) -> Option<String> {
        let reset = self.reset_epoch?;
        let left = reset - now_epoch;
        if left <= 0 {
            return None;
        }
        let mins = (left + 59) / 60;
        if mins >= 24 * 60 {
            let d = mins / (24 * 60);
            let h = (mins % (24 * 60)) / 60;
            Some(if h > 0 { format!("{d}d {h}h") } else { format!("{d}d") })
        } else if mins >= 60 {
            let h = mins / 60;
            let m = mins % 60;
            Some(if m > 0 { format!("{h}h {m}m") } else { format!("{h}h") })
        } else {
            Some(format!("{mins}m"))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountReading {
    pub account_id: u32,
    pub provider: Provider,
    pub label: String,
    pub state: UsageState,
    pub windows: Vec<QuotaWindow>,
    pub fetched_epoch: Option<i64>,
}

impl AccountReading {
    pub fn loading(a: &Account) -> Self {
        Self {
            account_id: a.id,
            provider: a.provider,
            label: a.label.clone(),
            state: UsageState::Loading,
            windows: Vec::new(),
            fetched_epoch: None,
        }
    }

    pub fn with_state(a: &Account, state: UsageState) -> Self {
        Self {
            account_id: a.id,
            provider: a.provider,
            label: a.label.clone(),
            state,
            windows: Vec::new(),
            fetched_epoch: None,
        }
    }

    pub fn primary(&self) -> Option<&QuotaWindow> {
        self.windows.first()
    }
}

fn json_ptr<'a>(root: &'a Json, path: &[&str]) -> Option<&'a Json> {
    let mut cur = root;
    for key in path {
        cur = cur.get(key)?;
    }
    Some(cur)
}

fn percent_val(v: &Json) -> Option<u8> {
    let n = v.as_f64()?;
    if !n.is_finite() {
        return None;
    }
    Some(n.clamp(0.0, 100.0).round() as u8)
}

/// Parses an RFC-3339 timestamp (`YYYY-MM-DDTHH:MM:SS(.frac)?(Z|+HH:MM|-HH:MM)`) into Unix seconds.
pub fn parse_rfc3339_epoch(s: &str) -> Option<i64> {
    let b = s.trim().as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || (b[10] != b'T' && b[10] != b't' && b[10] != b' ') || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let num = |range: std::ops::Range<usize>| std::str::from_utf8(b.get(range)?).ok()?.parse::<i64>().ok();
    let year = num(0..4)?;
    let month = num(5..7)?;
    let day = num(8..10)?;
    let hour = num(11..13)?;
    let minute = num(14..16)?;
    let second = num(17..19)?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let mut idx = 19;
    if b.get(idx) == Some(&b'.') {
        idx += 1;
        while b.get(idx).is_some_and(|c| c.is_ascii_digit()) {
            idx += 1;
        }
    }
    let tz_offset = match b.get(idx)? {
        b'Z' | b'z' => 0i64,
        sign @ (b'+' | b'-') => {
            let tz_h = num(idx + 1..idx + 3)?;
            let sep = if b.get(idx + 3) == Some(&b':') { 1 } else { 0 };
            let tz_m = num(idx + 3 + sep..idx + 5 + sep)?;
            let total = tz_h * 3600 + tz_m * 60;
            if *sign == b'+' { total } else { -total }
        }
        _ => return None,
    };
    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3600 + minute * 60 + second - tz_offset)
}

/// Howard Hinnant's civil-from-days algorithm (days since 1970-01-01).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = m + if m > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn parse_antigravity(value: &Json) -> Vec<QuotaWindow> {
    let groups = json_ptr(value, &["response", "groups"])
        .or_else(|| value.get("groups"))
        .and_then(Json::as_arr);
    let Some(groups) = groups else {
        return Vec::new();
    };
    let mut windows = Vec::new();
    for group in groups {
        let name = group.get("displayName").and_then(Json::as_str).unwrap_or("");
        let lower = name.to_ascii_lowercase();
        let is_gemini = lower.contains("gemini");
        let Some(buckets) = group.get("buckets").and_then(Json::as_arr) else {
            continue;
        };
        if !is_gemini && !groups.iter().any(|g| g.get("displayName").and_then(Json::as_str).is_some_and(|n| n.to_ascii_lowercase().contains("gemini"))) {
            // Allow non-Gemini group only if no Gemini group exists at all.
        } else if !is_gemini {
            continue;
        }
        for bucket in buckets {
            let id = bucket.get("bucketId").and_then(Json::as_str).unwrap_or("");
            let cadence = bucket.get("window").and_then(Json::as_str).unwrap_or(id);
            let minutes = match cadence.to_ascii_lowercase().as_str() {
                "5h" | "gemini-5h" => 300,
                "weekly" | "week" | "7d" | "gemini-weekly" => 10_080,
                _ => continue,
            };
            let fraction = json_ptr(bucket, &["remaining", "remainingFraction"])
                .or_else(|| bucket.get("remainingFraction"))
                .and_then(Json::as_f64);
            let Some(fraction) = fraction.filter(|v| v.is_finite() && (0.0..=1.0).contains(v)) else {
                continue;
            };
            let reset_epoch = json_ptr(bucket, &["remaining", "resetTime"])
                .or_else(|| bucket.get("resetTime"))
                .and_then(Json::as_str)
                .and_then(parse_rfc3339_epoch);
            windows.push(QuotaWindow {
                label: None,
                minutes,
                used_percent: ((1.0 - fraction) * 100.0).round() as u8,
                reset_epoch,
            });
        }
    }
    windows.sort_unstable_by_key(|w| w.minutes);
    windows
}

pub fn parse_antigravity_legacy(value: &Json) -> Vec<QuotaWindow> {
    let configs = json_ptr(value, &["userStatus", "cascadeModelConfigData", "clientModelConfigs"])
        .or_else(|| value.get("clientModelConfigs"))
        .and_then(Json::as_arr);
    let Some(configs) = configs else {
        return Vec::new();
    };
    ["Pro", "Flash"]
        .into_iter()
        .filter_map(|family| {
            let fam_lower = family.to_ascii_lowercase();
            let (fraction, model) = configs
                .iter()
                .filter(|m| {
                    let lbl = m
                        .get("label")
                        .or_else(|| m.get("displayName"))
                        .and_then(Json::as_str)
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    lbl.contains("gemini") && lbl.contains(&fam_lower) && !lbl.contains("lite") && !lbl.contains("image")
                })
                .filter_map(|m| {
                    let frac = json_ptr(m, &["quotaInfo", "remainingFraction"])?.as_f64()?;
                    (frac.is_finite() && (0.0..=1.0).contains(&frac)).then_some((frac, m))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))?;
            let reset_epoch = json_ptr(model, &["quotaInfo", "resetTime"])
                .and_then(Json::as_str)
                .and_then(parse_rfc3339_epoch);
            Some(QuotaWindow {
                label: Some(family.to_string()),
                minutes: 0,
                used_percent: ((1.0 - fraction) * 100.0).round() as u8,
                reset_epoch,
            })
        })
        .collect()
}

pub fn parse_gemini(value: &Json) -> Vec<QuotaWindow> {
    let Some(buckets) = value.get("buckets").and_then(Json::as_arr) else {
        return Vec::new();
    };
    ["Pro", "Flash"]
        .into_iter()
        .filter_map(|family| {
            let (remaining, bucket) = buckets
                .iter()
                .filter(|b| {
                    b.get("modelId").and_then(Json::as_str).is_some_and(|m| {
                        let m = m.to_ascii_lowercase();
                        if family == "Pro" {
                            m.contains("pro")
                        } else {
                            m.contains("flash") && !m.contains("flash-lite")
                        }
                    })
                })
                .filter_map(|b| {
                    let rem = b.get("remainingFraction")?.as_f64()?;
                    (rem.is_finite() && (0.0..=1.0).contains(&rem)).then_some((rem, b))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))?;
            let reset_epoch = bucket
                .get("resetTime")
                .and_then(Json::as_str)
                .and_then(parse_rfc3339_epoch);
            Some(QuotaWindow {
                label: Some(family.to_string()),
                minutes: 0,
                used_percent: ((1.0 - remaining) * 100.0).round() as u8,
                reset_epoch,
            })
        })
        .collect()
}

pub fn parse_claude(value: &Json) -> Vec<QuotaWindow> {
    [("five_hour", 300), ("seven_day", 10_080)]
        .into_iter()
        .filter_map(|(key, minutes)| {
            let entry = value.get(key)?;
            let used_percent = percent_val(entry.get("utilization")?)?;
            let reset_epoch = entry
                .get("resets_at")
                .and_then(Json::as_str)
                .and_then(parse_rfc3339_epoch);
            Some(QuotaWindow {
                label: None,
                minutes,
                used_percent,
                reset_epoch,
            })
        })
        .collect()
}

pub fn parse_codex(value: &Json) -> Vec<QuotaWindow> {
    ["primary_window", "secondary_window"]
        .into_iter()
        .filter_map(|key| {
            let entry = json_ptr(value, &["rate_limit", key])?;
            let used_percent = percent_val(entry.get("used_percent")?)?;
            let minutes = entry.get("limit_window_seconds")?.as_f64()? as i64 / 60;
            let reset_epoch = entry.get("reset_at").and_then(Json::as_f64).map(|n| n as i64);
            Some(QuotaWindow {
                label: None,
                minutes,
                used_percent,
                reset_epoch,
            })
        })
        .collect()
}

pub fn parse_local_codex(limits: &Json) -> Vec<QuotaWindow> {
    ["primary", "secondary"]
        .into_iter()
        .filter_map(|key| {
            let entry = limits.get(key)?;
            let used_percent = percent_val(entry.get("used_percent")?)?;
            let minutes = entry.get("window_minutes")?.as_f64()? as i64;
            let reset_epoch = entry.get("resets_at").and_then(Json::as_f64).map(|n| n as i64);
            Some(QuotaWindow {
                label: None,
                minutes,
                used_percent,
                reset_epoch,
            })
        })
        .collect()
}

pub fn parse_opencode(value: &Json, now_epoch: i64) -> Vec<QuotaWindow> {
    let Some(usage) = value.get("usage") else {
        return Vec::new();
    };
    [("rolling", 300), ("weekly", 10_080), ("monthly", 30 * 24 * 60)]
        .into_iter()
        .filter_map(|(name, minutes)| {
            let lane = usage.get(name)?;
            let used_percent = lane.get("percent").and_then(percent_val).or_else(|| {
                let used = lane.get("used")?.as_f64()?;
                let limit = lane.get("limit")?.as_f64()?;
                (limit > 0.0).then(|| (used * 100.0 / limit).clamp(0.0, 100.0).round() as u8)
            })?;
            let reset_epoch = lane
                .get("resetsAt")
                .or_else(|| lane.get("resets_at"))
                .and_then(Json::as_str)
                .and_then(parse_rfc3339_epoch)
                .or_else(|| {
                    lane.get("resetInSec")
                        .or_else(|| lane.get("reset_in_sec"))
                        .and_then(Json::as_f64)
                        .filter(|s| s.is_finite() && *s >= 0.0)
                        .map(|s| now_epoch.saturating_add(s as i64))
                });
            Some(QuotaWindow {
                label: None,
                minutes,
                used_percent,
                reset_epoch,
            })
        })
        .collect()
}

pub fn parse_zai(value: &Json) -> Vec<QuotaWindow> {
    if value.get("success").and_then(Json::as_bool) != Some(true) {
        return Vec::new();
    }
    let code = value.get("code").and_then(Json::as_f64).map(|n| n as i64).unwrap_or(0);
    if code != 200 {
        return Vec::new();
    }
    let Some(limits) = json_ptr(value, &["data", "limits"]).and_then(Json::as_arr) else {
        return Vec::new();
    };
    let mut windows = Vec::new();
    for entry in limits {
        if entry.get("type").and_then(Json::as_str).unwrap_or("") != "TOKENS_LIMIT" {
            continue;
        }
        let unit = entry.get("unit").and_then(Json::as_f64).map(|n| n as i64);
        let number = entry.get("number").and_then(Json::as_f64).map(|n| n as i64);
        let minutes = match (unit, number) {
            (Some(3), Some(5)) => 300,
            (Some(6), Some(1)) => 10_080,
            _ => continue,
        };
        let used_percent = entry.get("percentage").and_then(percent_val).or_else(|| {
            let current = entry
                .get("currentValue")
                .and_then(Json::as_f64)
                .or_else(|| entry.get("usage").and_then(Json::as_f64))?;
            let remaining = entry.get("remaining").and_then(Json::as_f64)?;
            let total = current + remaining;
            (total > 0.0).then(|| (current * 100.0 / total).clamp(0.0, 100.0).round() as u8)
        });
        let Some(used_percent) = used_percent else {
            continue;
        };
        let reset_epoch = entry
            .get("nextResetTime")
            .and_then(Json::as_f64)
            .map(|ms| (ms / 1000.0) as i64);
        windows.push(QuotaWindow {
            label: None,
            minutes,
            used_percent,
            reset_epoch,
        });
    }
    windows.sort_unstable_by_key(|w| w.minutes);
    windows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notch::json::parse;

    #[test]
    fn accounts_support_two_antigravity_and_disabling_chatgpt() {
        let mut accs = Accounts::default();
        // Disable ChatGPT / Codex (id 3)
        let codex_id = accs.items.iter().find(|a| a.provider == Provider::Codex).unwrap().id;
        assert!(accs.toggle(codex_id));
        // Add a second Antigravity account
        let agy2 = accs.add(Provider::Antigravity, Some("AGY Work".into()), "C:\\creds\\agy2.json".into());
        assert_eq!(accs.items.iter().filter(|a| a.provider == Provider::Antigravity && a.enabled).count(), 2);
        assert_eq!(accs.enabled().iter().filter(|a| a.provider == Provider::Codex).count(), 0);

        // Round-trip through file serialization
        let text = accs.serialize();
        let loaded = Accounts::parse(&text);
        assert_eq!(loaded.items, accs.items);
        assert_eq!(loaded.items.iter().find(|a| a.id == agy2).unwrap().source_hint(), "agy2.json");
    }

    #[test]
    fn rfc3339_parses_utc_and_offset() {
        assert_eq!(parse_rfc3339_epoch("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_rfc3339_epoch("2026-01-01T07:00:00+07:00"), parse_rfc3339_epoch("2026-01-01T00:00:00Z"));
        assert_eq!(parse_rfc3339_epoch("2026-05-15T12:30:45.123Z"), Some(1_778_848_245));
    }

    #[test]
    fn parses_all_provider_quota_payloads() {
        let agy = parse(r#"{"response":{"groups":[{"displayName":"Gemini","buckets":[{"window":"5h","remaining":{"remainingFraction":0.65,"resetTime":"2026-05-15T15:00:00Z"}},{"window":"weekly","remaining":{"remainingFraction":0.8}}]}]}}"#).unwrap();
        let w = parse_antigravity(&agy);
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].title(), "5h");
        assert_eq!(w[0].used_percent, 35);
        assert_eq!(w[1].title(), "7d");
        assert_eq!(w[1].used_percent, 20);

        let claude = parse(r#"{"five_hour":{"utilization":42.4,"resets_at":"2026-05-15T15:00:00Z"},"seven_day":{"utilization":15}}"#).unwrap();
        let w = parse_claude(&claude);
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].used_percent, 42);
        assert_eq!(w[1].used_percent, 15);

        let codex = parse(r#"{"rate_limit":{"primary_window":{"used_percent":61,"limit_window_seconds":18000,"reset_at":1778850000}}}"#).unwrap();
        let w = parse_codex(&codex);
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].title(), "5h");
        assert_eq!(w[0].used_percent, 61);

        let gemini = parse(r#"{"buckets":[{"modelId":"gemini-2.5-pro","remainingFraction":0.75},{"modelId":"gemini-2.5-flash","remainingFraction":0.90}]}"#).unwrap();
        let w = parse_gemini(&gemini);
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].title(), "Pro");
        assert_eq!(w[0].used_percent, 25);
        assert_eq!(w[1].title(), "Flash");
        assert_eq!(w[1].used_percent, 10);

        let oc = parse(r#"{"usage":{"rolling":{"percent":12,"resetInSec":3600},"weekly":{"used":30,"limit":100}}}"#).unwrap();
        let w = parse_opencode(&oc, 1_000_000);
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].used_percent, 12);
        assert_eq!(w[0].reset_epoch, Some(1_003_600));
        assert_eq!(w[1].used_percent, 30);

        let zai = parse(r#"{"success":true,"code":200,"data":{"limits":[{"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":54,"nextResetTime":1778850000000}]}}"#).unwrap();
        let w = parse_zai(&zai);
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].title(), "5h");
        assert_eq!(w[0].used_percent, 54);
    }
}
