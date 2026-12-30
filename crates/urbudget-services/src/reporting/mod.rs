//! Optional, first-party reporting. The only objects the command path can put on
//! the bounded channel are static catalogue names and a consent generation.
mod delivery;
mod signals;
use crate::i18n::tr;
use chrono::{NaiveDate, Utc};
use rusqlite::{Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicI64, Ordering},
        mpsc, Arc, OnceLock,
    },
    time::Instant,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const PRODUCT: &str = "product";
const HEALTH: &str = "diagnostics";
const ERROR: &str = "Reporting unavailable";
type Result<T> = std::result::Result<T, String>;
fn unavailable<T>(_: T) -> String {
    ERROR.to_owned()
}
fn random() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(unavailable)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
fn hash(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
fn supported(platform: &str, channel: &str) -> bool {
    matches!(
        (platform, channel),
        ("android", "play")
            | ("ios", "appstore")
            | ("windows", "store" | "direct")
            | ("linux" | "macos", "direct")
    )
}
fn today() -> NaiveDate {
    Utc::now().date_naive()
}
fn catalog() -> &'static Value {
    static C: OnceLock<Value> = OnceLock::new();
    C.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../web/reporting/catalog.json")).unwrap()
    })
}
fn stream(name: &str) -> Option<&'static str> {
    [PRODUCT, HEALTH].into_iter().find(|k| {
        catalog()[k]
            .as_array()
            .is_some_and(|a| a.iter().any(|s| s == name))
    })
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Batch {
    batch: String,
    owner: String,
    stream: String,
    day: NaiveDate,
    platform: String,
    channel: String,
    version: String,
    counts: BTreeMap<String, u8>,
}
#[derive(Serialize, Deserialize)]
struct Credential {
    secret: String,
    until: NaiveDate,
    deleting: bool,
}
#[derive(Default, Serialize, Deserialize)]
struct State {
    product: bool,
    diagnostics: bool,
    asked: bool,
    generation: i64,
    platform: String,
    channel: String,
    version: String,
    started: Option<NaiveDate>,
    #[serde(default)]
    fresh_start: bool,
    identity: Option<String>,
    #[serde(default)]
    identity_since: Option<NaiveDate>,
    credentials: BTreeMap<String, Credential>,
    queue: Vec<Batch>,
    collect_until: i64,
    next_try: i64,
    failures: u8,
    first_sync: bool,
}
impl State {
    fn enabled(&self) -> bool {
        self.product || self.diagnostics
    }
    fn lease(&self) -> bool {
        let remaining = self.collect_until.saturating_sub(Utc::now().timestamp());
        remaining > 0 && remaining <= 86400
    }
    fn prune(&mut self, now: NaiveDate) {
        self.queue
            .retain(|b| (0..=7).contains(&(now - b.day).num_days()));
        self.credentials.retain(|_, c| c.deleting || c.until >= now);
    }
    fn permission(&mut self, action: &str, enable: bool) -> Result<()> {
        let old = (self.product, self.diagnostics);
        match action {
            "product" => self.product = enable,
            "diagnostics" => self.diagnostics = enable,
            "off" | "delete" => {
                self.product = false;
                self.diagnostics = false;
            }
            "decline" => {
                self.asked = true;
                return Ok(());
            }
            "reset" => {}
            _ => return Err(unavailable(())),
        }
        self.asked = true;
        if old == (self.product, self.diagnostics) && !matches!(action, "reset" | "delete") {
            return Ok(());
        }
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or_else(|| unavailable(()))?;
        self.failures = 0;
        self.next_try = 0;
        if !self.enabled() {
            self.collect_until = 0;
        }
        if !self.product || action == "reset" {
            self.identity = None;
            self.identity_since = None;
            self.started = None;
            self.fresh_start = false;
        }
        if !self.diagnostics {
            self.first_sync = false;
        }
        if matches!(action, "delete" | "reset") {
            for c in self.credentials.values_mut() {
                c.deleting = true;
            }
            self.queue.clear();
        }
        self.queue.retain(|b| {
            if b.stream == PRODUCT {
                self.product
            } else {
                self.diagnostics
            }
        });
        Ok(())
    }
    fn credential(&mut self, day: NaiveDate, product: bool) -> Result<String> {
        if product {
            // Expiry of summaries alone would let an active installation keep
            // the same identifier indefinitely. Keep prior keys only for deletion.
            if !self
                .identity_since
                .is_some_and(|created| (0..90).contains(&(day - created).num_days()))
            {
                self.identity = None;
            }
            if let Some((id, c)) = self
                .identity
                .as_ref()
                .and_then(|id| self.credentials.get_mut(id).map(|c| (id, c)))
            {
                c.until = day + chrono::Days::new(91);
                return Ok(id.clone());
            }
        }
        if self.credentials.len() >= 128 {
            return Err(unavailable(()));
        }
        let secret = random()?;
        let id = hash(&secret);
        self.credentials.insert(
            id.clone(),
            Credential {
                secret,
                until: day + chrono::Days::new(if product { 91 } else { 31 }),
                deleting: false,
            },
        );
        if product {
            self.identity_since = Some(day);
            self.identity = Some(id.clone());
        }
        Ok(id)
    }
    fn count(&mut self, name: &str, day: NaiveDate) -> Result<()> {
        self.count_many(name, day, 1)
    }
    fn count_many(&mut self, name: &str, day: NaiveDate, units: u8) -> Result<()> {
        let kind = stream(name).ok_or_else(|| unavailable(()))?;
        let product = kind == PRODUCT;
        if !(if product {
            self.product
        } else {
            self.diagnostics
        }) || !self.lease()
            || self.version != VERSION
        {
            return Ok(());
        }
        let i = match self.queue.iter().position(|b| {
            b.day == day
                && b.stream == kind
                && b.version == self.version
                && b.channel == self.channel
                && b.platform == self.platform
        }) {
            Some(i) => i,
            None => {
                if self.queue.len() >= 32 {
                    return Ok(());
                }
                let owner = self.credential(day, product)?;
                self.queue.push(Batch {
                    batch: random()?,
                    owner,
                    stream: kind.into(),
                    day,
                    platform: self.platform.clone(),
                    channel: self.channel.clone(),
                    version: self.version.clone(),
                    counts: BTreeMap::new(),
                });
                self.queue.len() - 1
            }
        };
        let n = self.queue[i].counts.entry(name.into()).or_default();
        if matches!(
            name,
            "fresh"
                | "active"
                | "setup"
                | "offer"
                | "checkout"
                | "day1"
                | "day7"
                | "day14"
                | "day30"
                | "day90"
                | "reports"
                | "plan"
                | "assign"
                | "explained"
        ) {
            *n = 1;
        } else {
            *n = n.saturating_add(units);
        }

        if name == "syncOk" && self.first_sync {
            self.first_sync = false;
            self.count("firstSync", day)?;
        }
        Ok(())
    }
    fn visit(&mut self, fresh: bool) -> Result<()> {
        if self.product && self.lease() {
            if self.started.is_none() {
                self.fresh_start = fresh;
            }
            let start = *self.started.get_or_insert(today());
            if self.fresh_start && start == today() {
                self.count("fresh", today())?;
            }
            self.count("active", today())?;
            if let Some(name) = match (today() - start).num_days() {
                1 => Some("day1"),
                7 => Some("day7"),
                14 => Some("day14"),
                30 => Some("day30"),
                90 => Some("day90"),
                _ => None,
            } {
                self.count(name, today())?;
            }
        }
        Ok(())
    }
    fn view(&self) -> Value {
        // No deletion credential, reporting identifier or sync metadata in a UI reply.
        let queue: Vec<_> = self
            .queue
            .iter()
            .map(|b| {
                json!({
                    "day":b.day, "stream":b.stream,"version":b.version,"platform":b.platform,
                    "channel":b.channel,"counts":b.counts
                })
            })
            .collect();
        json!({"labels":labels(),"product":self.product,"diagnostics":self.diagnostics,"asked":self.asked,"pendingDeletion":self.credentials.values().any(|c|c.deleting),
          "collecting":self.enabled() && self.lease(),"queue":queue})
    }
}

// A single small, bounded document, never attached to the budget database.
// BEGIN IMMEDIATE also fences old foreground tasks from another window/process.
fn change<T>(file: &Path, f: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(unavailable)?;
    }
    let mut db = Connection::open(file).map_err(unavailable)?;
    db.busy_timeout(std::time::Duration::from_millis(500))
        .map_err(unavailable)?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(unavailable)?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS local_reports (id INTEGER PRIMARY KEY CHECK(id=1),version INTEGER NOT NULL,data TEXT NOT NULL);
        INSERT OR IGNORE INTO local_reports VALUES(1,1,'');").map_err(unavailable)?;
    let raw: String = tx
        .query_row(
            "SELECT data FROM local_reports WHERE id=1 AND version=1 AND length(data)<262144",
            [],
            |r| r.get(0),
        )
        .map_err(unavailable)?;
    let mut state = if raw.is_empty() {
        State::default()
    } else {
        serde_json::from_str(&raw).map_err(unavailable)?
    };
    state.prune(today());
    let result = f(&mut state)?;
    let data = serde_json::to_string(&state).map_err(unavailable)?;
    if data.len() >= 262144 {
        return Err(unavailable(()));
    }
    if raw != data {
        tx.execute("UPDATE local_reports SET data=?1 WHERE id=1", [data])
            .map_err(unavailable)?;
    }
    tx.commit().map_err(unavailable)?;
    Ok(result)
}

struct Sample {
    generation: i64,
    day: NaiveDate,
    name: &'static str,
    units: u8,
}
pub struct Reporting {
    path: PathBuf,
    active: Arc<AtomicI64>,
    tx: OnceLock<mpsc::SyncSender<Sample>>,
    delivery: Arc<std::sync::atomic::AtomicU8>,
    eligible: std::sync::atomic::AtomicBool,
    first: std::sync::atomic::AtomicBool,
    start: Instant,
    fresh: bool,
}
impl Reporting {
    pub fn new(dir: &Path, fresh: bool) -> Self {
        Self {
            path: dir.join("OptionalReports").join("reports.sqlite"),
            active: Arc::new(AtomicI64::new(0)),
            tx: OnceLock::new(),
            delivery: Default::default(),
            eligible: Default::default(),
            first: std::sync::atomic::AtomicBool::new(true),
            start: Instant::now(),
            fresh,
        }
    }
    fn start_worker(&self) {
        self.tx.get_or_init(|| {
            let (tx, rx) = mpsc::sync_channel::<Sample>(128);
            let path = self.path.clone();
            let _ = std::thread::Builder::new()
                .name("optional reports".into())
                .spawn(move || {
                    while let Ok(first) = rx.recv() {
                        let _ = change(&path, |s| {
                            for event in std::iter::once(first).chain(rx.try_iter().take(127)) {
                                if s.generation == event.generation && event.day == today() {
                                    s.count_many(event.name, event.day, event.units)?;
                                }
                            }
                            Ok(())
                        });
                    }
                });
            tx
        });
    }
    pub(crate) fn generation(&self) -> i64 {
        self.active.load(Ordering::Acquire)
    }
    fn sample(&self, generation: i64, name: &'static str) {
        self.sample_many(generation, name, 1);
    }
    fn sample_many(&self, generation: i64, name: &'static str, units: u8) {
        if generation != 0 {
            if let Some(tx) = self.tx.get() {
                let _ = tx.try_send(Sample {
                    units,
                    generation,
                    day: today(),
                    name,
                });
            }
        }
    }
    pub async fn command(&self, p: Value) -> Result<Value> {
        // An unprovisioned distribution cannot honor consent or deletion requests.
        // Keep its UI and database dormant. Debug builds use only the loopback path.
        if !cfg!(any(test, debug_assertions, feature = "test-support"))
            && option_env!("URBUDGET_REPORTS") != Some("1")
        {
            return Ok(json!({"hidden":true}));
        }
        let action = p["action"].as_str().unwrap_or("status");
        if action == "signal" {
            let name = match p["name"].as_str() {
                Some("offer") => "offer",
                Some("checkout") => "checkout",
                Some("setup") => "setup",
                Some("reports") => "reports",
                Some("plan") => "plan",
                Some("assign") => "assign",
                Some("updateOffered") => "updateOffered",
                Some("downloading") => "downloading",
                Some("updateReady") => "updateReady",
                Some("updateFailed") => "updateFailed",
                _ => return Err(unavailable(())),
            };
            self.sample(self.generation(), name);
            return Ok(Value::Null);
        }
        let file = self.path.clone();
        let tick = action == "tick";
        // A restored database must never qualify a test or preview distribution.
        // Only a lifecycle tick from this process can establish its channel.
        if tick {
            let valid = supported(std::env::consts::OS, p["channel"].as_str().unwrap_or(""));
            self.eligible.store(valid, Ordering::Release);
        }
        let eligible = self.eligible.load(Ordering::Acquire);
        let fresh = self.fresh;
        let first = eligible && tick && self.first.swap(false, Ordering::AcqRel);
        let elapsed = self.start.elapsed().as_millis();
        let retry = action != "status";
        let action = action.to_string();
        let (view, deliver, generation) = tokio::task::spawn_blocking(move || {
            change(&file, |s| {
                match action.as_str() {
                    "status" | "retry" => {
                        if action == "retry" && s.credentials.values().any(|c| c.deleting) {
                            s.next_try = 0;
                        }
                    }
                    "tick" => {
                        let platform = std::env::consts::OS;
                        let channel = p["channel"].as_str().unwrap_or("");
                        if !eligible {
                            return Ok((s.view(), false, 0));
                        }
                        let upgraded = !s.version.is_empty() && s.version != VERSION;
                        s.platform = platform.into();
                        s.channel = channel.into();
                        s.version = VERSION.into();
                        if upgraded {
                            // A reader must not send a historical schema as its own.
                            s.queue.retain(|b| b.version == VERSION);
                        }
                        if upgraded && s.lease() {
                            s.first_sync = s.diagnostics;
                            s.count("updated", today())?;
                            s.count("upgrade", today())?;
                        }
                        if first && s.lease() {
                            s.count("launch", today())?;
                            s.count(
                                if elapsed < 1000 {
                                    "readyFast"
                                } else if elapsed < 3000 {
                                    "readyMedium"
                                } else {
                                    "readySlow"
                                },
                                today(),
                            )?;
                        }
                        s.visit(fresh)?;
                    }
                    a => s.permission(a, p["enabled"].as_bool().unwrap_or(false))?,
                }
                Ok((
                    s.view(),
                    eligible && (s.enabled() || s.credentials.values().any(|c| c.deleting)),
                    if eligible && s.enabled() && s.lease() {
                        s.generation
                    } else {
                        0
                    },
                ))
            })
        })
        .await
        .map_err(unavailable)??;
        if deliver {
            self.start_worker();
        }
        self.active.store(generation, Ordering::Release);
        if deliver && (retry || view["pendingDeletion"] == true) {
            self.deliver();
        }
        Ok(view)
    }
}

fn labels() -> Value {
    json!({
    "title":tr("Optional reports"),
    "product":tr("Share feature usage"),
    "productHelp":tr("A random ID links daily feature counts on this device for up to 90 days."),
    "diagnostics":tr("Share technical diagnostics"),
    "diagnosticsHelp":tr("Send error codes and speed ranges for up to 30 days. No budget details."),
    "view":tr("View queued reports"),
    "off":tr("Turn off all reporting"),
    "reset":tr("Reset reporting ID"),
    "delete":tr("Delete reporting history"),
    "pending":tr("Deletion pending"),
    "decline":tr("No thanks"),
    "paused":tr("Reports paused"),
    "retry":tr("Try again"),
    "example":tr("Daily example"),
    "empty":tr("No queued reports")
    })
}

#[cfg(test)]
mod tests;
