//! One SQLite file per client. Every method opens a fresh connection so no
//! in-memory state can rescue a missing write. The server models v2 ordering,
//! rejection and last-receipt replay only. All fixtures use one budget scope.
use super::facts::*;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;
use tempfile::TempDir;

fn encode(x: &impl Serialize) -> String {
    serde_json::to_string(x).unwrap()
}
fn decode<T: DeserializeOwned>(s: String) -> T {
    serde_json::from_str(&s).unwrap()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Head {
    pub version: i64,
    pub facts: Facts,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Flight {
    device: String,
    attempt: i64,
    parent: i64,
    through: i64,
    pub candidate: Facts,
    lost: Vec<Displaced>,
}

#[derive(Debug, PartialEq, Clone)]
pub struct Receipt {
    request: Flight,
    pub accepted: bool,
}

pub struct Server {
    pub head: Head,
    receipts: BTreeMap<String, Receipt>,
}

impl Server {
    pub fn new(mut facts: Facts) -> Self {
        // One accepted bootstrap freezes line IDs before anyone edits. Only
        // this exact genesis snapshot can use offsets to disambiguate twins.
        for p in facts.posts.values_mut() {
            let mut taken: std::collections::BTreeSet<_> =
                p.lines.iter().map(|l| l.id.clone()).collect();
            for (i, line) in p.lines.iter_mut().enumerate() {
                if line.id.is_empty() {
                    line.id = format!("genesis-{i}");
                    while !taken.insert(line.id.clone()) {
                        line.id.push('_');
                    }
                }
            }
        }
        facts.project();
        Self {
            head: Head { version: 1, facts },
            receipts: BTreeMap::new(),
        }
    }

    pub fn commit(&mut self, request: &Flight) -> Receipt {
        if let Some(old) = self.receipts.get(&request.device) {
            if old.request.attempt == request.attempt {
                assert_eq!(old.request, *request);
                return old.clone();
            }
            assert_eq!(old.request.attempt + 1, request.attempt);
        } else {
            assert_eq!(request.attempt, 1);
        }
        let accepted = request.parent == self.head.version;
        if accepted {
            self.head = Head {
                version: request.parent + 1,
                facts: request.candidate.clone(),
            };
        }
        let receipt = Receipt {
            request: request.clone(),
            accepted,
        };
        self.receipts
            .insert(request.device.clone(), receipt.clone());
        receipt
    }
}

pub struct Client {
    name: String,
    dir: TempDir,
}

fn head(c: &Connection) -> Head {
    decode(
        c.query_row("SELECT head FROM state", [], |r| r.get(0))
            .unwrap(),
    )
}

fn flight(c: &Connection) -> Option<Flight> {
    c.query_row("SELECT frozen FROM state", [], |r| {
        r.get::<_, Option<String>>(0)
    })
    .unwrap()
    .map(decode)
}

fn pending(c: &Connection) -> Vec<(i64, Vec<Edit>)> {
    c.prepare("SELECT seq, body FROM authored ORDER BY seq")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, decode(r.get(1)?))))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn view(c: &Connection) -> (Facts, Vec<Displaced>, i64) {
    let mut facts = head(c).facts;
    let mut lost = vec![];
    let mut through = 0;
    for (seq, edits) in pending(c) {
        lost.extend(facts.apply(&edits));
        through = seq;
    }
    facts.project();
    (facts, lost, through)
}

fn settle(c: &Connection, through: i64, lost: &[Displaced]) {
    for item in lost {
        c.execute("INSERT INTO recovery VALUES (?1)", [encode(item)])
            .unwrap();
    }
    c.execute("DELETE FROM authored WHERE seq<=?1", [through])
        .unwrap();
}

impl Client {
    pub fn new(name: &str, h: &Head) -> Self {
        let d = Self {
            name: name.into(),
            dir: tempfile::tempdir().unwrap(),
        };
        let c = d.db();
        c.execute_batch(
            "
            CREATE TABLE state(head TEXT NOT NULL, attempt INTEGER NOT NULL, frozen TEXT);
            CREATE TABLE authored(seq INTEGER PRIMARY KEY AUTOINCREMENT, body TEXT NOT NULL);
            CREATE TABLE recovery(body TEXT NOT NULL);
        ",
        )
        .unwrap();
        c.execute("INSERT INTO state VALUES (?1,0,NULL)", [encode(h)])
            .unwrap();
        d
    }

    fn db(&self) -> Connection {
        Connection::open(self.dir.path().join("client.db")).unwrap()
    }

    pub fn backup_count(&self) -> usize {
        std::fs::read_dir(self.dir.path())
            .unwrap()
            .flatten()
            .filter(|f| f.path().extension().is_some_and(|e| e == "sqlite3"))
            .count()
    }

    pub fn read_backup(&self) -> Head {
        let p = self.dir.path().join("pre-adoption.sqlite3");
        let c = Connection::open_with_flags(p, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let ok: String = c
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ok, "ok");
        head(&c)
    }

    // Single-writer test model. Version 0 denotes an old local file.
    // Simulate dying between the verified backup and adoption.
    pub fn adopt(&self, h: &Head, interrupt: bool) {
        self.adopt_with_edits(h, vec![], interrupt);
    }

    pub fn adopt_with_edits(&self, h: &Head, imported: Vec<Edit>, interrupt: bool) {
        let mut c = self.db();
        let old = head(&c);
        if old.version != 0 {
            return;
        }
        assert!(pending(&c).is_empty() && flight(&c).is_none());
        let path = self.dir.path().join("pre-adoption.sqlite3");
        if !path.exists() {
            c.backup("main", &path, None).unwrap();
        }
        assert_eq!(self.read_backup(), old);
        let tx = c.transaction().unwrap();
        assert_eq!(head(&tx), old);
        tx.execute("UPDATE state SET head=?1", [encode(h)]).unwrap();
        if !imported.is_empty() {
            tx.execute(
                "INSERT INTO authored(body) VALUES (?1)",
                [encode(&imported)],
            )
            .unwrap();
        }
        view(&tx);
        if !interrupt {
            tx.commit().unwrap();
        }
    }

    pub fn current(&self) -> Facts {
        view(&self.db()).0
    }
    pub fn outstanding(&self) -> Vec<(i64, Vec<Edit>)> {
        pending(&self.db())
    }
    pub fn last_loss(&self) -> Option<Displaced> {
        self.db()
            .query_row(
                "SELECT body FROM recovery ORDER BY rowid DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap()
            .map(decode)
    }

    pub fn edit(&self, edits: Vec<Edit>) {
        self.append(edits, false);
    }

    // Undo can cancel the newest local batch only while it is unfrozen.
    pub fn cancel_tail(&self) -> bool {
        let mut c = self.db();
        let tx = c.transaction().unwrap();
        let frozen = flight(&tx).map_or(0, |f| f.through);
        let n = tx
            .execute(
                "DELETE FROM authored WHERE seq=(SELECT max(seq) FROM authored) AND seq>?1",
                [frozen],
            )
            .unwrap();
        tx.commit().unwrap();
        n == 1
    }
    pub fn append(&self, edits: Vec<Edit>, interrupt: bool) {
        let mut c = self.db();
        let tx = c.transaction().unwrap();
        assert!(head(&tx).version > 0);
        tx.execute("INSERT INTO authored(body) VALUES (?1)", [encode(&edits)])
            .unwrap();
        view(&tx);
        if !interrupt {
            tx.commit().unwrap();
        }
    }

    pub fn receive(&self, h: &Head) {
        let mut c = self.db();
        let tx = c.transaction().unwrap();
        assert!(flight(&tx).is_none(), "resolve receipt first");
        if h.version <= head(&tx).version {
            return;
        }
        tx.execute("UPDATE state SET head=?1", [encode(h)]).unwrap();
        view(&tx); // The view is disposable. No write to authored.
        tx.commit().unwrap();
    }

    pub fn prepare(&self) -> Option<Flight> {
        let mut c = self.db();
        let tx = c.transaction().unwrap();
        if let Some(f) = flight(&tx) {
            return Some(f);
        }
        let parent = head(&tx);
        let (candidate, lost, through) = view(&tx);
        if through == 0 {
            return None;
        }
        if candidate == parent.facts {
            settle(&tx, through, &lost);
            tx.commit().unwrap();
            return None;
        }
        let attempt: i64 = tx
            .query_row("SELECT attempt+1 FROM state", [], |r| r.get(0))
            .unwrap();
        let f = Flight {
            device: self.name.clone(),
            parent: parent.version,
            attempt,
            through,
            candidate,
            lost,
        };
        tx.execute(
            "UPDATE state SET attempt=?1, frozen=?2",
            params![attempt, encode(&f)],
        )
        .unwrap();
        tx.commit().unwrap();
        Some(f)
    }

    pub fn acknowledge(&self, receipt: &Receipt, interrupt: bool) -> bool {
        let mut c = self.db();
        let tx = c.transaction().unwrap();
        let f = &receipt.request;
        if flight(&tx).as_ref() != Some(f) {
            return false;
        }
        if receipt.accepted {
            let h = Head {
                version: f.parent + 1,
                facts: f.candidate.clone(),
            };
            tx.execute("UPDATE state SET head=?1", [encode(&h)])
                .unwrap();
            settle(&tx, f.through, &f.lost);
        }
        // A stale parent drops the attempted transmission, never authored work.
        tx.execute("UPDATE state SET frozen=NULL", []).unwrap();
        view(&tx);
        if !interrupt {
            tx.commit().unwrap();
        }
        true
    }

    pub fn sync(&self, s: &mut Server) {
        for _ in 0..4 {
            if flight(&self.db()).is_none() {
                self.receive(&s.head);
            }
            let Some(f) = self.prepare() else { return };
            let receipt = s.commit(&f);
            assert!(self.acknowledge(&receipt, false));
        }
        panic!("did not drain");
    }
}
