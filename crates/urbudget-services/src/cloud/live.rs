//! The socket signals work. Only HTTP reconciliation can acknowledge a save or move a cursor.
use super::{Cloud, Session};
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, Weak},
    time::{Duration, Instant},
};
use tokio::{sync::Notify, task::JoinHandle, time::timeout};
use tokio_tungstenite::{
    connect_async_with_config,
    tungstenite::{client::IntoClientRequest, protocol::WebSocketConfig, Message},
};

const WAIT: Duration = Duration::from_secs(8);
const LEASE: Duration = Duration::from_secs(25);
// Give concurrent publishers one short, fixed window to share a feed read.
const INCOMING: Duration = Duration::from_millis(35);
const SECOND: Duration = Duration::from_secs(1);

#[derive(Clone, PartialEq, Eq)]
struct Scope {
    recipient: String,
    installation: String,
    epoch: String,
    generation: String,
    session_epoch: u64,
}

#[derive(Default)]
struct Batch {
    // A due pass may include more edits that arrive during bootstrap.
    claimed: bool,
    saved: Option<(Instant, Instant)>,
    last_save: Option<Instant>,
    last_publish: Option<Instant>,
    burst: u8,
}

impl Batch {
    fn idle(&self, now: Instant) -> bool {
        // A delay imposed by this batch is not an idle period.
        self.last_save
            .max(self.last_publish)
            .is_none_or(|t| now.duration_since(t) >= 4 * SECOND)
    }

    fn save(&mut self, now: Instant, fast: bool) {
        if self.idle(now) {
            self.burst = 0;
        }
        self.last_save = Some(now);
        let first = self.saved.map_or(now, |s| s.0);
        let (quiet, cap) = if fast { (450, 1200) } else { (2000, 15000) };
        let mut due = (now + Duration::from_millis(quiet)).min(first + Duration::from_millis(cap));
        if let Some(last) = self.last_publish {
            if self.burst >= 5 {
                // Count sustained batches, not total lifetime edits. Independent
                // human saves stay responsive. Rate-limit holds still win in v2.
                due = due.max(last + if fast { SECOND } else { SECOND * 4 });
            }
        }
        self.saved = Some((first, due));
    }
}

#[derive(Default)]
struct Schedule {
    // File commits carry their own path. The empty path is a wake for
    // catalog-only changes from the host and has no power to flush a file.
    batches: std::collections::HashMap<PathBuf, Batch>,
    immediate: bool,
    hint: Option<Instant>,
    retry: Option<Instant>,
    offered: Option<Instant>,
    running: usize,
    fast: bool,
}

impl Schedule {
    fn save(&mut self, now: Instant, folder: &Path) {
        self.batches
            .entry(folder.to_owned())
            .or_default()
            .save(now, self.fast);
    }
    fn wake(&mut self, now: Instant, save: bool) {
        if save {
            self.save(now, Path::new(""));
        } else {
            self.immediate = true;
        }
    }
    fn incoming(&mut self, now: Instant) {
        self.hint.get_or_insert(now + INCOMING);
    }
    fn contested(&mut self, now: Instant) {
        // The next writer may be asleep. Pace the fallback read without
        // postponing a live head notification or claiming other files.
        self.retry.get_or_insert(now + SECOND / 2);
    }
    fn due(&self, now: Instant) -> Option<Instant> {
        if self.running != 0 {
            return None;
        }
        let at = if self.immediate {
            now
        } else {
            self.batches
                .values()
                .filter_map(|batch| batch.saved.map(|s| s.1))
                .chain(self.hint)
                .chain(self.retry)
                .min()?
        };
        Some(self.offered.map_or(at, |offer| at.max(offer + SECOND)))
    }
    fn pending(&self, folder: &Path) -> bool {
        self.batches
            .get(folder)
            .is_some_and(|batch| batch.saved.is_some() && !(batch.claimed && self.running != 0))
    }
    // Only claim batches due when the pass starts. Later commits and earlier
    // reads leave the deadline intact. An explicit flush claims every batch.
    fn start(&mut self, now: Instant, flush: bool) {
        self.running += 1;
        self.batches.retain(|_, batch| {
            batch.claimed = batch.saved.is_some_and(|(_, due)| flush || due <= now);
            if batch.claimed {
                batch.saved = None;
                batch.burst = batch.burst.saturating_add(1);
                batch.last_publish = Some(now);
            }
            batch.saved.is_some() || !batch.idle(now)
        });
        self.immediate = false;
        self.hint = None;
        self.retry = None;
        self.offered = None;
    }
}

// A socket is a hint channel. Only a later authenticated HTTP pass can
// retire an authorization failure. Keep no bearer token in this gate.
struct Refusal {
    scope: Scope,
    until: Instant,
    needs_refresh: bool,
    attempts: u32,
}

#[derive(Default)]
struct State {
    schedule: Schedule,
    scope: Option<Scope>,
    socket: Option<JoinHandle<()>>,
    serial: u64,
    stopped: u64,
    challenge: u64,
    refusal: Option<Refusal>,
    until: Option<Instant>,
    observed: u64,
    hinted: u64,
    deferred: std::collections::HashSet<PathBuf>,
}
impl State {
    fn can_connect(&self, scope: &Scope, now: Instant) -> bool {
        self.refusal.as_ref().is_none_or(|gate|
            gate.scope != *scope || (!gate.needs_refresh && now >= gate.until))
    }

    fn reject(&mut self, serial: u64, status: u16, retry_after: Option<u64>, now: Instant) -> bool {
        if self.serial != serial { return false; }
        let Some(scope) = self.scope.clone() else { return false };
        // A successful upgrade may be followed immediately by a 4001
        // close. Only a stable interval resets the backoff for this scope.
        let attempts = self.refusal.as_ref()
            .filter(|g| g.scope == scope && now.saturating_duration_since(g.until) < 60 * SECOND)
            .map_or(0, |g| (g.attempts + 1).min(6));
        let needs_refresh = status != 429;
        let seconds = if status == 429 {
            retry_after.unwrap_or(60).clamp(1, 86_400)
        } else if status == 4001 && attempts == 0 {
            0 // normal lease expiry
        } else {
            (1u64 << attempts).min(60)
        };
        self.challenge = self.challenge.wrapping_add(1);
        self.refusal = Some(Refusal {
            scope, until: now + Duration::from_secs(seconds), needs_refresh, attempts,
        });
        // Invalidate frames from this task before waking a waiter. Do not
        // abort the task from inside itself or clear a pending file batch.
        self.socket.take();
        self.serial = self.serial.wrapping_add(1);
        if needs_refresh { self.schedule.wake(now, false); }
        needs_refresh
    }

    fn refreshed(&mut self, ticket: u64, recipient: &str, session_epoch: u64) {
        if let Some(gate) = &mut self.refusal {
            if ticket == self.challenge && gate.scope.recipient == recipient
                && gate.scope.session_epoch == session_epoch {
                gate.needs_refresh = false;
            }
        }
    }

    fn disconnect(&mut self) {
        if let Some(task) = self.socket.take() {
            task.abort();
        }
        self.scope = None;
        self.serial = self.serial.wrapping_add(1);
        self.observed = 0;
        self.hinted = 0;
        self.schedule.hint = None;
    }
    fn frame(&mut self, serial: u64, msg: &Value) -> bool {
        if serial != self.serial || msg["v"] != 1 {
            return false;
        }
        let Some(scope) = &self.scope else {
            return false;
        };
        match msg["type"].as_str() {
            Some("ready") => {}
            Some("changed") => {
                if msg["epoch"] == scope.epoch {
                    let Some(seq) = msg["through"].as_str().and_then(|s| s.parse::<u64>().ok())
                    else {
                        return false;
                    };
                    if seq <= self.observed.max(self.hinted) {
                        return false;
                    }
                    self.hinted = seq;
                    self.schedule.incoming(Instant::now());
                    return true;
                }
            }
            _ => return false,
        }
        self.schedule.wake(Instant::now(), false);
        true
    }
}

#[derive(Default)]
struct Inner {
    state: Mutex<State>,
    signal: Notify,
}
impl Inner {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn wake(&self, save: bool) {
        self.lock().schedule.wake(Instant::now(), save);
        self.signal.notify_one();
    }
}
pub(super) struct Coordinator(Arc<Inner>);
type Registry = Mutex<Vec<(PathBuf, Weak<Inner>)>>;
fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(Default::default)
}
fn local_change(path: &Path, save: bool) {
    let mut entries = registry().lock().unwrap_or_else(|e| e.into_inner());
    entries.retain(|(root, weak)| {
        let Some(inner) = weak.upgrade() else {
            return false;
        };
        // Most editors close immediately after a save, or with no edit at
        // all. Only bypass debounce for a known, blocked incoming head.
        if path.starts_with(root) {
            if save {
                let folder = path.parent().unwrap_or(Path::new("."));
                inner.lock().schedule.save(Instant::now(), folder);
                inner.signal.notify_one();
            } else if inner.lock().deferred.remove(path) {
                inner.wake(false);
            }
        }
        true
    });
}
impl Drop for Coordinator {
    fn drop(&mut self) {
        self.stop();
    }
}
pub(super) struct Pass(Arc<Inner>);
impl Drop for Pass {
    fn drop(&mut self) {
        let mut s = self.0.lock();
        s.schedule.running -= 1;
        if s.until.is_some() {
            s.until = Some(Instant::now() + LEASE);
        }
        drop(s);
        self.0.signal.notify_one();
    }
}
impl Coordinator {
    pub(super) fn new(root: &Path) -> Self {
        let inner = Arc::new(Inner::default());
        crate::store::on_local_commit(local_change);
        registry()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((root.to_path_buf(), Arc::downgrade(&inner)));
        Self(inner)
    }
    pub(super) fn pending(&self, folder: &Path) -> bool {
        self.0.lock().schedule.pending(folder)
    }
    pub(super) fn start(&self, flush: bool) -> Pass {
        self.0.lock().schedule.start(Instant::now(), flush);
        Pass(self.0.clone())
    }
    pub(super) fn refresh_ticket(&self) -> u64 {
        self.0.lock().challenge
    }
    pub(super) fn refreshed(&self, ticket: u64, recipient: &str, session_epoch: u64) {
        self.0.lock().refreshed(ticket, recipient, session_epoch);
        self.0.signal.notify_one();
    }
    pub(super) fn stop(&self) {
        let mut s = self.0.lock();
        s.disconnect();
        s.stopped = s.stopped.wrapping_add(1);
        s.until = None;
        s.deferred.clear();
        s.schedule = Schedule {
            running: s.schedule.running,
            ..Schedule::default()
        };
        self.0.signal.notify_waiters();
    }
    pub(super) fn editor_blocked(&self, path: &Path, blocked: bool) {
        let mut s = self.0.lock();
        if blocked {
            s.deferred.insert(path.to_owned());
        } else {
            s.deferred.remove(path);
        }
    }
    pub(super) fn observed(&self, recipient: &str, epoch: &str, cursor: u64) {
        self.covered(recipient, epoch, cursor, false);
    }
    // A receipt proves exactly one publication. Never skip an unseen peer
    // event to suppress our own echo. The durable feed cursor is untouched.
    pub(super) fn published(&self, recipient: &str, epoch: &str, sequence: u64) {
        self.covered(recipient, epoch, sequence, true);
    }
    fn covered(&self, recipient: &str, epoch: &str, cursor: u64, single: bool) {
        let mut s = self.0.lock();
        if s.scope
            .as_ref()
            .is_some_and(|scope| scope.recipient == recipient && scope.epoch == epoch)
        {
            if single && cursor > s.observed.saturating_add(1) {
                s.hinted = s.hinted.max(cursor);
                s.schedule.hint = Some(Instant::now());
                self.0.signal.notify_one();
                return;
            }
            s.observed = s.observed.max(cursor);
            if s.hinted <= s.observed {
                s.schedule.hint = None;
            }
        }
    }
}

/// A bounded wait off the host's command queue. A dropped offer is retried until sync_now
/// actually starts. All windows share a socket and the existing installation operation lock.
pub async fn wait(cloud: &Cloud, library: &crate::Library) -> Result<bool, String> {
    let inner = &cloud.live.0;
    let stopped = inner.lock().stopped;
    let Some(recipient) = cloud.selected_account() else {
        return Err("Signed out".into());
    };
    let account = library.lock().account_state(&recipient)?;
    let boot = &account["bootstrap"];
    let generation = boot["keyGeneration"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let epoch = boot["catalogEpoch"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let installation = account["installationId"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let eligible = account["protocol"] == 2
        && account["registered"] == true
        && boot["live"] == true
        && !generation.is_empty()
        && !epoch.is_empty()
        && !installation.is_empty()
        && account["enabled"] == true;
    let scope = Scope {
        recipient,
        generation,
        epoch,
        installation,
        session_epoch: cloud
            .account_epoch
            .load(std::sync::atomic::Ordering::SeqCst),
    };
    let connect = {
        let mut s = inner.lock();
        if s.stopped != stopped { return Ok(false); }
        if s.until.is_none() && s.refusal.as_ref().is_some_and(|g| g.needs_refresh && g.scope == scope) {
            s.schedule.wake(Instant::now(), false);
        }
        if s.schedule.running == 0 && s.until.is_some_and(|t| t <= Instant::now()) {
            s.disconnect();
        }
        s.until = Some(Instant::now() + LEASE);
        s.schedule.fast = boot["fastSaves"] == true;
        if !eligible
            || s.scope.as_ref() != Some(&scope)
            || s.socket.as_ref().is_some_and(|t| t.is_finished())
        {
            s.disconnect();
        }
        (eligible && s.socket.is_none() && s.can_connect(&scope, Instant::now())).then_some(s.serial)
    };
    // No coordinator mutex during credential reads or network I/O.
    if let Some(serial) = connect.filter(|_| super::v2::read_key(cloud, &scope.recipient, &scope.generation).is_some()) {
        let session = cloud.session().map_err(String::from)?;
        if cloud.selected_account().as_ref() != Some(&scope.recipient) {
            return Ok(false);
        }
        let mut s = inner.lock();
        if s.socket.is_none() && s.serial == serial && s.stopped == stopped
            && s.can_connect(&scope, Instant::now())
            && session.epoch == scope.session_epoch
            && s.until.is_some()
            && session.epoch
                == cloud
                    .account_epoch
                    .load(std::sync::atomic::Ordering::SeqCst)
        {
            s.scope = Some(scope.clone());
            s.socket = Some(crate::executor().spawn(listen(inner.clone(), scope, session, serial)));
        }
    }
    let end = Instant::now() + WAIT;
    loop {
        let notified = inner.signal.notified();
        let now = Instant::now();
        let next = {
            let mut s = inner.lock();
            if s.stopped != stopped || s.until.is_none() || now >= end {
                return Ok(false);
            }
            let due = s.schedule.due(now).unwrap_or(end);
            if due <= now {
                s.schedule.offered = Some(now);
                return Ok(true);
            }
            due.min(end)
        };
        let _ = timeout(next.saturating_duration_since(now), notified).await;
    }
}

/// UI metadata changes coalesce like saves. Protocol continuations must
/// reconcile promptly without claiming any other file's pending edits.
pub fn saved(cloud: &Cloud) {
    cloud.live.0.wake(true);
}
pub fn signal(cloud: &Cloud) {
    cloud.live.0.wake(false);
}

pub(super) fn contested(cloud: &Cloud) {
    cloud.live.0.lock().schedule.contested(Instant::now());
    cloud.live.0.signal.notify_one();
}

pub fn stop(cloud: &Cloud) {
    cloud.live.stop()
}

async fn listen(inner: Arc<Inner>, scope: Scope, session: Session, serial: u64) {
    let active = || {
        let s = inner.lock();
        s.serial == serial
            && s.until
                .is_some_and(|t| s.schedule.running != 0 || t > Instant::now())
    };
    let mut delay = 1u64;
    while active() {
        let started = Instant::now();
        let mut url = super::site();
        if let Some(rest) = url.strip_prefix("https://") {
            url = format!("wss://{rest}");
        } else if cfg!(debug_assertions)
            && (url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:"))
        {
            url = url.replacen("http:", "ws:", 1);
        } else {
            return;
        }
        let Ok(mut request) = format!("{url}/api/v2/sync/live").into_client_request() else {
            return;
        };
        for (name, value) in [
            ("authorization", format!("Bearer {}", session.token)),
            ("x-sync-installation", scope.installation.clone()),
            ("x-sync-epoch", scope.epoch.clone()),
            ("x-sync-generation", scope.generation.clone()),
        ] {
            let Ok(header) = value.parse() else { return };
            request.headers_mut().insert(name, header);
        }
        let config = WebSocketConfig::default()
            .max_message_size(Some(1024))
            .max_frame_size(Some(1024));
        let connection = timeout(
            SECOND * 10,
            connect_async_with_config(request, Some(config), true),
        )
        .await;
        if let Ok(Ok((mut ws, _))) = connection {
            let mut ping = false;
            let mut last = Instant::now();
            while active() {
                match timeout(SECOND * 15, ws.next()).await {
                    Ok(Some(Ok(Message::Text(text)))) => {
                        if text.as_str() != "pong" {
                            let Ok(frame) = serde_json::from_str::<Value>(&text) else {
                                break;
                            };
                            if inner.lock().frame(serial, &frame) {
                                inner.signal.notify_one();
                            }
                        }
                        last = Instant::now();
                        ping = false;
                    }
                    Ok(Some(Ok(Message::Close(Some(reason)))))
                        if u16::from(reason.code) == 4001 =>
                    {
                        if inner.lock().reject(serial, 4001, None, Instant::now()) {
                            inner.signal.notify_one();
                        }
                        return;
                    }
                    Ok(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => {}
                    Err(_) if !ping => {
                        if last.elapsed() >= SECOND * 45 {
                            if !matches!(
                                timeout(SECOND * 5, ws.send(Message::Text("ping".into()))).await,
                                Ok(Ok(()))
                            ) {
                                break;
                            }
                            ping = true;
                        }
                    }
                    _ => break,
                }
            }
        } else if let Ok(Err(tokio_tungstenite::tungstenite::Error::Http(ref res))) = connection {
            let status = res.status().as_u16();
            if matches!(status, 401 | 403 | 404 | 409 | 429) {
                let retry = res.headers().get("retry-after")
                    .and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
                if inner.lock().reject(serial, status, retry, Instant::now()) {
                    inner.signal.notify_one();
                }
                return;
            }
        }
        if !active() {
            return;
        }
        if started.elapsed() > SECOND * 60 {
            delay = 1
        }
        let jitter = getrandom::u32().unwrap_or_default() as u64 % (delay * 500);
        tokio::time::sleep(Duration::from_millis(delay * 500 + jitter)).await;
        delay = (delay * 2).min(60);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn offer_is_retained_and_save_during_pass_survives_completion() {
        let t = Instant::now();
        let mut scheduler = Schedule {
            fast: true,
            ..Default::default()
        };
        scheduler.wake(t, true);
        assert_eq!(scheduler.due(t), Some(t + Duration::from_millis(450)));
        scheduler.offered = Some(t + SECOND);
        assert_eq!(scheduler.due(t + SECOND), Some(t + 2 * SECOND));
        scheduler.start(t + 2 * SECOND, false);
        scheduler.wake(t + 3 * SECOND, true);
        assert!(scheduler.due(t + 4 * SECOND).is_none());
        scheduler.running -= 1;
        assert!(scheduler.due(t + 4 * SECOND).unwrap() <= t + 4 * SECOND);
        scheduler.start(t + 4 * SECOND, false);
        scheduler.running -= 1;
        assert_eq!(scheduler.due(t + 4 * SECOND), None);
    }
    #[test]
    fn continuous_saves_have_a_deadline_and_burst_control() {
        let t = Instant::now();
        let mut s = Schedule {
            fast: true,
            ..Default::default()
        };
        for n in 0..40 {
            s.wake(t + Duration::from_millis(n * 100), true)
        }
        assert_eq!(s.due(t), Some(t + Duration::from_millis(1200)));
        for n in 4..9 {
            let now = t + SECOND * n;
            s.start(now, false);
            s.running -= 1;
            s.wake(now, true);
        }
        assert_eq!(s.due(t + SECOND * 8), Some(t + SECOND * 9));
        s.wake(t + SECOND * 11, true);
        s.start(t + SECOND * 12, false);
        s.running -= 1;
        s.wake(t + SECOND * 12, true);
        assert_eq!(s.due(t + SECOND * 12), Some(t + SECOND * 13));
        s.start(t + SECOND * 16, false);
        s.running -= 1;
        let later = t + SECOND * 21;
        s.wake(later, true);
        assert_eq!(s.due(later), Some(later + Duration::from_millis(450)));
    }
    #[test]
    fn a_new_save_during_bootstrap_cannot_revoke_a_due_file() {
        for fast in [true, false] {
            let mut schedule = Schedule { fast, ..Default::default() };
            let start = Instant::now();
            let (a, b) = (Path::new("a"), Path::new("b"));
            schedule.save(start, a);
            let due = schedule.due(start).unwrap();
            schedule.start(due, false);
            schedule.save(due + SECOND / 4, a);
            schedule.save(due + SECOND / 4, b);
            assert!(!schedule.pending(a));
            assert!(schedule.pending(b));
            schedule.running -= 1;
            assert!(schedule.pending(a));
            assert!(schedule.due(due).is_some());
        }
    }

    #[test]
    fn a_contested_update_waits_for_a_hint_without_postponing_other_work() {
        let t = Instant::now();
        let mut s = Schedule::default();
        s.start(t, false);
        s.contested(t);
        s.contested(t + SECOND / 4);
        assert_eq!(s.due(t), None);
        s.running -= 1;
        assert_eq!(s.due(t), Some(t + SECOND / 2));
        s.incoming(t + SECOND / 4);
        s.contested(t + SECOND / 4);
        assert_eq!(s.due(t), Some(t + SECOND / 4 + INCOMING));
        s.wake(t, false);
        assert_eq!(s.due(t), Some(t));
        s.start(t, true);
        s.running -= 1;
        assert_eq!(s.due(t), None);
    }

    #[test]
    fn incoming_bursts_share_a_read_without_starving_saves_or_immediate_work() {
        let t = Instant::now();
        let mut s = Schedule::default();
        s.save(t, Path::new("a"));
        for i in 0..100 {
            s.incoming(t + Duration::from_millis(i));
            assert_eq!(s.due(t), Some(t + INCOMING));
        }
        s.start(t + INCOMING, false);
        s.incoming(t + SECOND);
        assert_eq!(s.due(t), None);
        s.running -= 1;
        assert_eq!(s.due(t), Some(t + SECOND + INCOMING));
        s.start(t + SECOND + INCOMING, false);
        s.running -= 1;
        s.incoming(t + 2 * SECOND);
        assert_eq!(s.due(t), Some(t + 2 * SECOND));
        s.wake(t, false);
        assert_eq!(s.due(t), Some(t));
    }

    #[test]
    fn early_reads_never_claim_a_later_file_or_reset_sustained_throttling() {
        for fast in [false, true] {
            let mut s = Schedule {
                fast,
                ..Default::default()
            };
            let start = Instant::now();
            let (a, b) = (Path::new("a"), Path::new("b"));
            let quiet = Duration::from_millis(if fast { 450 } else { 2000 });
            s.save(start, a);
            s.save(start + SECOND / 4, b);
            s.incoming(start);
            s.start(start + SECOND / 3, false);
            assert!(s.pending(a) && s.pending(b));
            s.running -= 1;
            assert_eq!(s.due(start), Some(start + quiet));
            s.start(start + quiet, false);
            s.running -= 1;
            assert!(!s.pending(a) && s.pending(b));
            assert_eq!(s.due(start), Some(start + quiet + SECOND / 4));
            let mut now = start + quiet;
            for n in 1..10 {
                let edit = now + SECOND / 3;
                s.save(edit, a);
                s.wake(edit, false);
                s.start(edit, false);
                s.running -= 1;
                assert!(s.pending(a));
                now = if n >= 5 {
                    now + if fast { SECOND } else { SECOND * 4 }
                } else {
                    edit + quiet
                };
                assert_eq!(s.due(edit), Some(now));
                s.start(now, false);
                s.running -= 1;
            }
            s.save(now, b);
            s.start(now, true);
            assert!(!s.pending(b));
        }
    }

    fn connected() -> Coordinator {
        let coordinator = Coordinator(Arc::new(Inner::default()));
        coordinator.0.lock().scope = Some(Scope {
            recipient: "account".into(),
            installation: "i".into(),
            epoch: "one".into(),
            generation: "1".into(),
            session_epoch: 1,
        });
        coordinator.observed("account", "one", 5);
        coordinator
    }

    #[test]
    fn a_rejected_socket_waits_for_a_new_matching_http_pass() {
        for status in [401, 403, 404, 409, 4001] {
            let c = connected();
            let mut s = c.0.lock();
            let scope = s.scope.clone().unwrap();
            let old = s.challenge;
            let now = Instant::now();
            s.schedule.save(now, Path::new("pending"));
            assert!(s.reject(0, status, None, now));
            let later = now + 90 * SECOND;
            assert_eq!(s.schedule.due(now), Some(now));
            s.schedule.start(now, false);
            assert!(s.schedule.pending(Path::new("pending")));
            let ticket = s.challenge;
            assert!(!s.reject(0, status, None, now));
            s.refreshed(old, "account", 1);
            s.refreshed(ticket, "someone else", 1);
            s.refreshed(ticket, "account", 2);
            assert!(!s.can_connect(&scope, later));
            let mut other = scope.clone();
            other.session_epoch += 1;
            assert!(s.can_connect(&other, now));
            s.refreshed(ticket, "account", 1);
            assert!(s.can_connect(&scope, later));
            let serial = s.serial;
            assert!(s.reject(serial, status, None, now));
            let ticket = s.challenge;
            s.refreshed(ticket, "account", 1);
            assert!(!s.can_connect(&scope, now));
            // After sustained service a normal lease expiry is immediate.
            let serial = s.serial;
            assert!(s.reject(serial, 4001, None, later));
            let ticket = s.challenge;
            s.refreshed(ticket, "account", 1);
            assert!(s.can_connect(&scope, later));
        }
    }

    #[test]
    fn socket_rate_limits_survive_disconnect_without_triggering_http() {
        let c = connected();
        let mut s = c.0.lock();
        let scope = s.scope.clone().unwrap();
        let now = Instant::now();
        assert!(!s.reject(0, 429, Some(120), now));
        s.disconnect();
        assert_eq!(s.schedule.due(now), None);
        assert!(!s.can_connect(&scope, now + 119 * SECOND));
        assert!(s.can_connect(&scope, now + 120 * SECOND));
    }

    #[test]
    fn receipt_suppresses_only_its_own_echo_and_never_a_gap_or_other_wake() {
        let hint = |n: u64| json!({"type":"changed","v":1,"epoch":"one","through":n.to_string()});
        let c = connected();
        let now = Instant::now();
        assert!(c.0.lock().frame(0, &hint(6)));
        c.published("other", "one", 6);
        c.published("account", "other", 6);
        assert!(c.0.lock().schedule.hint.is_some());
        c.0.lock().schedule.wake(now, true);
        c.published("account", "one", 6);
        assert_eq!(c.0.lock().schedule.due(now), Some(now + 2 * SECOND));
        assert!(!c.0.lock().frame(0, &hint(6)));
        c.published("account", "one", 8);
        assert_eq!(c.0.lock().observed, 6);
        let at = Instant::now();
        assert!(c.0.lock().schedule.due(at).unwrap() <= at);
        c.observed("account", "one", 8);
        assert!(c.0.lock().frame(0, &hint(10)));
        c.published("account", "one", 9);
        assert!(c.0.lock().schedule.hint.is_some());
        c.0.lock().schedule.wake(now, false);
        c.observed("account", "one", 10);
        assert_eq!(c.0.lock().schedule.due(now), Some(now));
    }

    #[test]
    fn closing_a_different_editor_is_silent_and_a_stopped_pass_stays_stopped() {
        let root = tempfile::tempdir().unwrap();
        let c = Coordinator::new(root.path());
        let path = root.path().join("a");
        c.editor_blocked(&path, true);
        local_change(&root.path().join("b"), false);
        assert!(!c.0.lock().schedule.immediate);
        local_change(&path, false);
        assert!(c.0.lock().schedule.immediate);
        let pass = c.start(false);
        c.0.lock().until = Some(Instant::now() - SECOND);
        drop(pass);
        assert!(c.0.lock().until.unwrap() > Instant::now());
        local_change(&path, false);
        assert!(!c.0.lock().schedule.immediate);
        let pass = c.start(false);
        c.stop();
        drop(pass);
        assert!(c.0.lock().until.is_none());
    }

    #[test]
    fn hints_cannot_move_cursor_and_old_connections_cannot_wake_a_new_login() {
        let mut s = State {
            scope: Some(Scope {
                recipient: "a".into(),
                installation: "i".into(),
                epoch: "old".into(),
                generation: "1".into(),
                session_epoch: 1,
            }),
            observed: 9,
            ..Default::default()
        };
        let change = |seq: &str| json!({"type":"changed","v":1,"epoch":"old","through":seq});
        assert!(!s.frame(0, &change("8")));
        assert!(s.frame(0, &change("9007199254740993")));
        assert!(!s.frame(0, &change("9007199254740993")));
        assert!(!s.frame(0, &change("10")));
        assert_eq!(s.observed, 9);
        assert!(s.frame(
            0,
            &json!({"v":1,"type":"changed","epoch":"next","through":"1"})
        ));
        assert!(s.frame(0, &json!({"v":1,"type":"ready"})));
        s.disconnect();
        assert!(!s.frame(0, &change("11")));
    }
}
