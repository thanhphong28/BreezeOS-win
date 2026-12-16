use nacre_core::ai_usage::{AccountReading, Accounts, UsageState};
use nacre_platform::ai_usage::{self, Worker};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct Store {
    accounts: Accounts,
    readings: HashMap<u32, AccountReading>,
    worker: Option<Worker>,
    last_fetch: Option<Instant>,
    refreshing: bool,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

pub fn file_path() -> PathBuf {
    crate::paths::config_dir().join("ai_accounts.txt")
}

fn ensure_store<'a>(g: &'a mut Option<Store>) -> &'a mut Store {
    g.get_or_insert_with(|| {
        let accounts = std::fs::read_to_string(file_path())
            .map(|t| Accounts::parse(&t))
            .unwrap_or_default();
        Store {
            accounts,
            readings: HashMap::new(),
            worker: None,
            last_fetch: None,
            refreshing: false,
        }
    })
}

pub fn with_accounts<R>(f: impl FnOnce(&mut Accounts) -> R) -> R {
    let mut g = STORE.lock().unwrap_or_else(|e| e.into_inner());
    let st = ensure_store(&mut g);
    f(&mut st.accounts)
}

pub fn snapshot_accounts() -> Accounts {
    with_accounts(|a| a.clone())
}

pub fn enabled_count() -> usize {
    with_accounts(|a| a.items.iter().filter(|x| x.enabled).count())
}

pub fn is_refreshing() -> bool {
    let g = STORE.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().is_some_and(|s| s.refreshing)
}

pub fn readings() -> Vec<AccountReading> {
    let mut g = STORE.lock().unwrap_or_else(|e| e.into_inner());
    let st = ensure_store(&mut g);
    st.accounts
        .items
        .iter()
        .filter(|a| a.enabled)
        .map(|a| match st.readings.get(&a.id) {
            Some(r) => AccountReading {
                label: a.label.clone(),
                provider: a.provider,
                ..r.clone()
            },
            None => AccountReading::loading(a),
        })
        .collect()
}

pub fn save() {
    let text = with_accounts(|a| a.serialize());
    let path = file_path();
    let write = || -> std::io::Result<()> {
        use std::io::Write;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, &path)
    };
    if let Err(e) = write() {
        nacre_platform::log::line("AITokens", &format!("simpan gagal: {e}"));
    }
}

pub fn refresh_now() {
    let mut g = STORE.lock().unwrap_or_else(|e| e.into_inner());
    let st = ensure_store(&mut g);
    let enabled = st.accounts.enabled();
    let enabled_ids: std::collections::HashSet<u32> = enabled.iter().map(|a| a.id).collect();
    st.readings.retain(|id, _| enabled_ids.contains(id));
    if enabled.is_empty() {
        st.refreshing = false;
        drop(g);
        crate::notch::tokens_changed();
        return;
    }
    if st.worker.is_none() {
        st.worker = Some(ai_usage::spawn_worker(|| {
            crate::notch::tokens_changed();
        }));
    }
    if let Some(w) = &st.worker {
        if w.requests.send(enabled).is_ok() {
            st.refreshing = true;
            st.last_fetch = Some(Instant::now());
        }
    }
}

pub fn refresh_if_stale(max_age: Duration) {
    let need = {
        let mut g = STORE.lock().unwrap_or_else(|e| e.into_inner());
        let st = ensure_store(&mut g);
        !st.refreshing
            && st.accounts.items.iter().any(|a| a.enabled)
            && st.last_fetch.map_or(true, |t| t.elapsed() >= max_age)
    };
    if need {
        refresh_now();
    }
}

pub fn save_and_refresh() {
    save();
    refresh_now();
    crate::notch::tokens_changed();
}

/// Pulls completed readings from the background worker into the shared cache.
pub fn drain_results() -> bool {
    let mut g = STORE.lock().unwrap_or_else(|e| e.into_inner());
    let st = ensure_store(&mut g);
    let mut updated = false;
    if let Some(w) = &st.worker {
        while let Ok(batch) = w.results.try_recv() {
            updated = true;
            st.refreshing = false;
            for r in batch {
                // Keep previous valid windows on transient Unavailable errors (Muelle pattern),
                // while clearing on SignIn.
                let keep_prev = r.state == UsageState::Unavailable
                    && r.windows.is_empty()
                    && st
                        .readings
                        .get(&r.account_id)
                        .is_some_and(|prev| !prev.windows.is_empty());
                if keep_prev {
                    if let Some(prev) = st.readings.get_mut(&r.account_id) {
                        prev.state = UsageState::Unavailable;
                    }
                } else {
                    st.readings.insert(r.account_id, r);
                }
            }
        }
    }
    updated
}
