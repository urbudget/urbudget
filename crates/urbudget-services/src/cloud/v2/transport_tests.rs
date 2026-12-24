//! Real loopback bodies. Send the headers first and change the session
//! before returning the last bytes, as can happen during account changes.
use super::*;
use std::io::{BufRead, BufReader, Write};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
use std::time::Duration;
use urbudget_sync_transport::{Authentication, Client};

struct Login {
    origin: String,
    valid: Arc<AtomicBool>,
    headers: mpsc::Sender<()>,
}
impl Authentication for Login {
    fn request(&self, method: Method, path: &str) -> Result<reqwest::RequestBuilder> {
        Ok(reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap()
            .request(method, format!("{}{path}", self.origin)))
    }
    fn check(&self) -> Result<()> {
        if !self.valid.load(Ordering::SeqCst) {
            return Err("session changed".into());
        }
        let _ = self.headers.send(());
        Ok(())
    }
    fn failure(&self, status: u16, _: Value) -> String {
        format!("server {status}")
    }
}

fn fixture(
    status: u16,
    body: &'static str,
    incomplete: bool,
    switch: bool,
    page: bool,
) -> Client<Login> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let valid = Arc::new(AtomicBool::new(true));
    let (headers, checked) = mpsc::channel();
    let auth = Login {
        origin,
        valid: valid.clone(),
        headers,
    };
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        for line in BufReader::new(&stream).lines() {
            if line.unwrap().is_empty() {
                break;
            }
        }
        let length = body.len() + usize::from(incomplete);
        write!(
            stream,
            "HTTP/1.1 {status} Test\r\nConnection: close\r\nContent-Length: {length}\r\n"
        )
        .unwrap();
        if page {
            let payload = json!({"format":"x","meta":"","context":{},"length":length});
            write!(stream, "X-Sync-Payload: {payload}\r\n").unwrap();
        }
        stream.write_all(b"\r\n").unwrap();
        // Request sent and headers accepted. The body is still pending.
        for _ in 0..2 {
            checked.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        if switch {
            valid.store(false, Ordering::SeqCst);
        }
        stream.write_all(body.as_bytes()).unwrap();
    });
    Client {
        auth,
        installation: "device".into(),
    }
}

#[test]
fn session_changes_fence_catalog_and_error_bodies() {
    crate::block_on(async {
        let boot = json!({"catalogEpoch":"e","keyGeneration":"1"});
        for status in [200, 401, 409] {
            let client = fixture(status, "{}", false, true, false);
            assert_eq!(
                client.catalog(&boot, true).await.unwrap_err(),
                "session changed"
            );
        }
    });
}

#[test]
fn a_tls_protocol_failure_is_not_a_retryable_disconnect() {
    use std::io::Read;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("https://{}", listener.local_addr().unwrap());
    let (headers, _) = mpsc::channel();
    let auth = Login {
        origin,
        headers,
        valid: Arc::new(AtomicBool::new(true)),
    };
    let client = Client {
        auth,
        installation: "device".into(),
    };
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut input = [0; 4096];
        assert!(stream.read(&mut input).unwrap() > 0);
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
            .unwrap();
    });
    let error = crate::block_on(async {
        client
            .json(Method::GET, "/bootstrap", None)
            .await
            .unwrap_err()
    });
    worker.join().unwrap();
    assert_eq!(error, "Sync could not establish a valid connection.");
}

#[test]
fn catalog_and_content_distinguish_disconnects_from_invalid_data() {
    crate::block_on(async {
        let boot = json!({"catalogEpoch":"e","keyGeneration":"1"});
        let client = fixture(200, "{}", true, false, false);
        assert!(client
            .catalog(&boot, false)
            .await
            .unwrap_err()
            .starts_with("OFFLINE:"));
        let client = fixture(200, "{", false, false, false);
        assert_eq!(
            client.catalog(&boot, false).await.unwrap_err(),
            "Unreadable sync response."
        );
        let bad = client
            .request(Method::GET, "/bad")
            .unwrap()
            .header("X-Test", "invalid\nheader");
        assert!(!client
            .read_json(bad)
            .await
            .unwrap_err()
            .starts_with("OFFLINE:"));
        let head: Head = serde_json::from_value(json!({
            "budgetId":"b","incarnation":"i","version":"2","keyGeneration":"1",
            "state":"active","updatedSequence":"1","updatedAt":"","device":"d"
        }))
        .unwrap();
        let client = fixture(200, "xyz", true, false, true);
        assert!(client
            .page(&boot, &head, Some("1"))
            .await
            .unwrap_err()
            .starts_with("OFFLINE:"));
        let client = fixture(200, "xyz", false, true, true);
        assert_eq!(
            client.page(&boot, &head, Some("1")).await.unwrap_err(),
            "session changed"
        );
    });
}
