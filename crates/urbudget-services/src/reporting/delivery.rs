use super::*;
use std::sync::atomic::AtomicU8;

fn endpoint() -> Option<String> {
    let site = crate::cloud::site();
    // Never send preview or automated traffic to a live endpoint. Distribution
    // builds require an explicit packaging decision in addition to opt-in.
    if cfg!(debug_assertions) || cfg!(feature = "test-support") {
        let url = reqwest::Url::parse(&site).ok()?;
        if url.scheme() != "http"
            || !matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
        {
            return None;
        }
    } else if option_env!("URBUDGET_REPORTS") != Some("1") || site != "https://urbudget.app" {
        return None;
    }
    Some(format!("{site}/api/v1/reports/v1"))
}
// Changes arriving during a request need another pass (especially a delete
// during a lost reply). Coalesce callers without losing a wakeup at shutdown.
const IDLE: u8 = 0;
const RUNNING: u8 = 1;
const AGAIN: u8 = 2;
fn request_pass(state: &AtomicU8) -> bool {
    state.try_update(Ordering::AcqRel, Ordering::Acquire, |v| {
        Some(if v == IDLE { RUNNING } else { AGAIN })
    }) == Ok(IDLE)
}
fn another_pass(state: &AtomicU8) -> bool {
    state.try_update(Ordering::AcqRel, Ordering::Acquire, |v| {
        Some(if v == AGAIN { RUNNING } else { IDLE })
    }) == Ok(AGAIN)
}
impl Reporting {
    pub(super) fn deliver(&self) {
        let Some(base) = endpoint() else { return };
        if !request_pass(&self.delivery) {
            return;
        }
        let state = self.delivery.clone();
        let path = self.path.clone();
        let active = self.active.clone();
        let fresh = self.fresh;
        tokio::task::spawn_blocking(move || loop {
            let _ = crate::block_on(deliver(&path, &base, &active, fresh));
            if !another_pass(&state) {
                break;
            }
        });
    }
}
fn hex(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|v| v.is_ascii_hexdigit() && !v.is_ascii_uppercase())
}
pub(super) async fn deliver(
    path: &Path,
    base: &str,
    active: &AtomicI64,
    fresh: bool,
) -> Result<()> {
    let now = Utc::now().timestamp();
    let Some((generation, enabled)) = change(path, |s| {
        if s.next_try > now && s.next_try <= now + 21600 {
            return Ok(None);
        }
        // Persist the retry boundary before an ambiguous network operation.
        s.failures = s.failures.saturating_add(1).min(9);
        s.next_try = now + (30_i64 << s.failures).min(21600);
        Ok(Some((s.generation, s.enabled() && !s.channel.is_empty())))
    })?
    else {
        return Ok(());
    };
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(unavailable)?;
    // Deletion is available even while intake is paused, and acknowledged separately.
    for _ in 0..8 {
        let Some((owner, secret)) = change(path, |s| {
            Ok(s.credentials
                .iter()
                .find(|(_, c)| c.deleting)
                .map(|(id, c)| (id.clone(), c.secret.clone())))
        })?
        else {
            break;
        };
        if !hex(&secret) || hash(&secret) != owner {
            return Err(unavailable(()));
        }
        let reply = client
            .post(format!("{base}/forget"))
            .json(&json!({"secret":secret}))
            .send()
            .await
            .map_err(unavailable)?;
        if reply.status() != 204 {
            return Err(unavailable(()));
        }
        change(path, |s| {
            s.credentials.remove(&owner);
            Ok(())
        })?;
    }
    if enabled {
        let mut policy = client
            .get(format!("{base}/policy"))
            .send()
            .await
            .map_err(unavailable)?
            .error_for_status()
            .map_err(unavailable)?;
        if policy.content_length().is_some_and(|n| n > 1024) {
            return Err(unavailable(()));
        }
        let mut data = Vec::new();
        while let Some(chunk) = policy.chunk().await.map_err(unavailable)? {
            if chunk.len() > 1024 - data.len() {
                return Err(unavailable(()));
            }
            data.extend_from_slice(&chunk);
        }
        let policy: Value = serde_json::from_slice(&data).map_err(unavailable)?;
        let ready = change(path, |s| {
            if generation != s.generation {
                return Ok(false);
            }
            s.collect_until = if policy["collect"] == true {
                now + 86400
            } else {
                0
            };
            if !s.lease() {
                s.queue.clear();
                return Ok(false);
            }
            // A cold return after the previous policy expired must count as a visit.
            s.visit(fresh)?;
            Ok(true)
        })?;
        if ready {
            active.store(generation, Ordering::Release);
        } else {
            let _ = active.compare_exchange(generation, 0, Ordering::AcqRel, Ordering::Acquire);
        }
        if ready && policy["upload"] == true {
            for _ in 0..8 {
                // A closed UTC day is immutable. The exact same batch and ID survive
                // process death after server commit and before local acknowledgement.
                let Some(batch) = change(path, |s| {
                    Ok(if s.generation == generation && s.lease() {
                        s.queue.iter().find(|b| b.day < today()).cloned()
                    } else {
                        None
                    })
                })?
                else {
                    break;
                };
                if !batch.valid() {
                    return Err(unavailable(()));
                }
                let reply = client
                    .post(format!("{base}/daily"))
                    .json(&batch)
                    .send()
                    .await
                    .map_err(unavailable)?;
                if reply.status() != 204 {
                    return Err(unavailable(()));
                }
                change(path, |s| {
                    if s.generation == generation {
                        s.queue.retain(|b| b.batch != batch.batch);
                    }
                    Ok(())
                })?;
            }
        }
    }
    change(path, |s| {
        if s.generation == generation {
            s.failures = 0;
            s.next_try = if s.credentials.values().any(|c| c.deleting) {
                0
            } else {
                now + 3600
            };
        }
        Ok(())
    })
}
impl Batch {
    fn valid(&self) -> bool {
        hex(&self.batch)
            && hex(&self.owner)
            && self.version == VERSION
            && self.platform == std::env::consts::OS
            && supported(&self.platform, &self.channel)
            && !self.counts.is_empty()
            && self
                .counts
                .iter()
                .all(|(k, v)| *v > 0 && stream(k) == Some(self.stream.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    #[test]
    fn changes_arriving_during_delivery_are_coalesced() {
        let state = AtomicU8::new(IDLE);
        assert!(request_pass(&state));
        assert!(!request_pass(&state));
        assert!(!request_pass(&state));
        assert!(another_pass(&state));
        assert!(!another_pass(&state));
        assert!(request_pass(&state));
    }
    #[test]
    fn lost_reply_resends_only_frozen_bytes_and_offline_erasure_survives_restart() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("q");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let mut bodies = vec![];
            for n in 0..5 {
                let (mut tcp, _) = listener.accept().unwrap();
                let mut request = vec![];
                let mut byte = [0; 1];
                while !request.ends_with(b"\r\n\r\n") {
                    tcp.read_exact(&mut byte).unwrap();
                    request.push(byte[0]);
                }
                let header = String::from_utf8(request).unwrap().to_ascii_lowercase();
                assert!(!header.contains("authorization:") && !header.contains("cookie:"));
                if n == 0 || n == 2 {
                    assert!(header.starts_with("get /policy "));
                    let p = r#"{"collect":true,"upload":true}"#;
                    write!(
                        tcp,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        p.len(),
                        p
                    )
                    .unwrap();
                } else {
                    assert!(header.starts_with(if n == 4 {
                        "post /forget "
                    } else {
                        "post /daily "
                    }));
                    let len = header
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length: "))
                        .unwrap()
                        .parse::<usize>()
                        .unwrap();
                    let mut bytes = vec![0; len];
                    tcp.read_exact(&mut bytes).unwrap();
                    bodies.push(bytes);
                    if n != 1 {
                        tcp.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                            .unwrap();
                    }
                }
            }
            bodies
        });
        let yesterday = today() - chrono::Days::new(1);
        let secret = change(&path, |s| {
            s.platform = std::env::consts::OS.into();
            s.channel = "direct".into();
            s.version = VERSION.into();
            s.permission(PRODUCT, true)?;
            s.collect_until = Utc::now().timestamp() + 60;
            s.count("manual", yesterday)?;
            Ok(s.credentials.values().next().unwrap().secret.clone())
        })
        .unwrap();
        let send = || crate::block_on(deliver(&path, &base, &AtomicI64::new(0), false));
        assert!(send().is_err());
        change(&path, |s| {
            s.next_try = 0;
            s.count("manual", today())
        })
        .unwrap();
        send().unwrap();
        change(&path, |s| {
            assert_eq!(s.queue.len(), 1);
            assert_eq!(s.queue[0].day, today());
            s.permission("delete", false)
        })
        .unwrap();
        send().unwrap();
        assert!(!change(&path, |s| Ok(s.view()["pendingDeletion"]
            .as_bool()
            .unwrap()))
        .unwrap());
        let requests = server.join().unwrap();
        assert_eq!(requests[0], requests[1]);
        let report: Value = serde_json::from_slice(&requests[0]).unwrap();
        assert_eq!(report["counts"], json!({"manual":1}));
        assert_eq!(report["day"], yesterday.to_string());
        assert_eq!(report["owner"], hash(&secret));
        assert_eq!(
            serde_json::from_slice::<Value>(&requests[2]).unwrap(),
            json!({"secret":secret})
        );
    }
}
