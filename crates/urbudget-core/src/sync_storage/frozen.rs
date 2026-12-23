//! Keep the exact TEXT records older installations use for interrupted uploads.
//! SQLite's JSON parser otherwise builds a node per ciphertext byte while Rust
//! and SQLite also hold full copies of the serialized record.
use super::{Result, UploadIntent};
use crate::budgets::DeliverySlot;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::Serialize;
use std::io::{self, BufRead, BufReader, BufWriter, Seek, Write};

// A large TEXT column would be materialized in full by sqlite3_column_text.
// Select its rowid instead, and keep the SELECT active through blob_open and
// the last read. Even on read-only connections both see the same snapshot.
// All other storage types still pass through the strict TEXT decoder.
pub(super) const SOURCE: &str =
    "CASE WHEN typeof(data)='text' AND octet_length(data)>=1048576 THEN NULL ELSE data END, rowid";
const CHUNK: usize = 64 * 1024;

pub(super) fn read<T: serde::de::DeserializeOwned>(
    db: &Connection,
    table: &str,
    row: &rusqlite::Row<'_>,
) -> Result<T> {
    if !matches!(
        row.get_ref(0).map_err(err)?,
        rusqlite::types::ValueRef::Null
    ) {
        #[cfg(feature = "test-support")]
        crate::test_support::sync_metrics::count("record_read_bytes", row.get_ref(0).map_err(err)?.as_bytes().map_err(err)?.len());
        return super::json_column(row);
    }
    let id: i64 = row.get(1).map_err(err)?;
    let column = db.blob_open("main", table, "data", id, true).map_err(err)?;
    #[cfg(feature = "test-support")]
    crate::test_support::sync_metrics::count("record_read_bytes", column.len());
    serde_json::from_reader(BufReader::with_capacity(CHUNK, column)).map_err(err)
}

pub(crate) fn slot(db: &Connection, account: &str) -> Result<Option<DeliverySlot>> {
    db.query_row(
        &format!("SELECT {SOURCE} FROM delivery_slot WHERE account_id=?1"),
        [account],
        |row| Ok(read(db, "delivery_slot", row)),
    )
    .optional()
    .map_err(err)?
    .transpose()
}

// Compare exact JSON bytes without building a second serialized ledger or
// ciphertext array. A mismatching prefix is distinct from an I/O failure.
pub(super) fn matches(
    db: &Connection,
    table: &str,
    row: &rusqlite::Row<'_>,
    value: &impl Serialize,
) -> Result<bool> {
    match row.get_ref(0).map_err(err)? {
        rusqlite::types::ValueRef::Null => {
            let id: i64 = row.get(1).map_err(err)?;
            let column = db.blob_open("main", table, "data", id, true).map_err(err)?;
            #[cfg(feature = "test-support")]
            crate::test_support::sync_metrics::count("comparison_input_bytes", column.len());
            compare(BufReader::with_capacity(CHUNK, column), value)
        }
        text => {
            let bytes = text.as_str().map_err(err)?.as_bytes();
            #[cfg(feature = "test-support")]
            crate::test_support::sync_metrics::count("comparison_input_bytes", bytes.len());
            compare(bytes, value)
        }
    }
}

fn compare(source: impl BufRead, value: &impl Serialize) -> Result<bool> {
    struct Compare<R> {
        source: R,
        different: bool,
    }
    impl<R: BufRead> Write for Compare<R> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let buf = self.source.fill_buf()?;
            let n = bytes.len().min(buf.len());
            if buf[..n] != bytes[..n] || (n == 0 && !bytes.is_empty()) {
                self.different = true;
                return Err(io::ErrorKind::InvalidData.into());
            }
            self.source.consume(n);
            Ok(n)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut check = Compare {
        source,
        different: false,
    };
    let result = serde_json::to_writer(&mut check, value);
    if check.different {
        return Ok(false);
    }
    result.map_err(err)?;
    Ok(check.source.fill_buf().map_err(err)?.is_empty())
}

pub(super) fn intent<C: Serialize>(tx: &Transaction<'_>, value: &UploadIntent<C>) -> Result<()> {
    persist(
        tx,
        "sync_upload_v2",
        "INSERT INTO sync_upload_v2(operation_id,data,state) VALUES(?1,?2,'prepared')",
        &value.operation_id,
        value.payload.len(),
        value,
    )
}

pub(crate) fn prepare(tx: &Transaction<'_>, account: &str, slot: &DeliverySlot) -> Result<()> {
    persist(
        tx,
        "delivery_slot",
        "INSERT INTO delivery_slot VALUES(?1,?2)",
        account,
        slot.payload.len(),
        slot,
    )
}

pub(crate) fn receive(tx: &Transaction<'_>, account: &str, slot: &DeliverySlot) -> Result<()> {
    persist(
        tx,
        "delivery_slot",
        "UPDATE delivery_slot SET data=?2 WHERE account_id=?1",
        account,
        slot.payload.len(),
        slot,
    )
}

struct Inline<'a>(&'a mut Vec<u8>, usize);
impl Write for Inline<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.len() > self.1 - self.0.len() {
            return Err(io::ErrorKind::WriteZero.into());
        }
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}

struct Size(usize);
impl Write for Size {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self
            .0
            .checked_add(bytes.len())
            .ok_or(io::ErrorKind::InvalidData)?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

// The binding itself is indexed so it cannot be written through blob_open.
// Count large ledgers before allocating to avoid repeated growth through
// multi-megabyte buffers on each incoming edit.
pub(super) fn binding_json(record: &super::BindingRecord<'_>) -> Result<String> {
    #[cfg(feature = "test-support")]
    crate::test_support::sync_metrics::count("binding_serializations", if record.base.transactions.len() < 8192 { 1 } else { 2 });
    if record.base.transactions.len() < 8192 {
        return serde_json::to_string(record).map_err(err);
    }
    let mut size = Size(0);
    serde_json::to_writer(&mut size, record).map_err(err)?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size.0).map_err(err)?;
    serde_json::to_writer(&mut bytes, record).map_err(err)?;
    String::from_utf8(bytes).map_err(err)
}

// Stage 6.3 used a direct json_valid check. Applying it to rtrim(data)
// validates the same TEXT, but SQLite only needs to parse the four-byte
// scalar when reserving the row. Change known, empty queues only, under
// the existing immediate transaction. Never copy an old frozen operation
// or drop its table, writer-floor triggers or retirement guards.
fn upgrade_empty(tx: &Transaction<'_>, table: &str) -> Result<()> {
    const INTENT: &str = "CREATE TABLE sync_upload_v2(operation_id TEXT PRIMARY KEY, data TEXT NOT NULL CHECK(json_valid(data)), state TEXT NOT NULL CHECK(state IN ('prepared','terminal')), receipt TEXT CHECK(receipt IS NULL OR json_valid(receipt)))";
    const SLOT: &str = "CREATE TABLE delivery_slot(account_id TEXT PRIMARY KEY,data TEXT NOT NULL CHECK(json_valid(data)))";
    let sql: String = tx
        .query_row(
            "SELECT sql FROM sqlite_schema WHERE type='table' AND name=?1",
            [table],
            |row| row.get(0),
        )
        .map_err(err)?;
    match sql.as_str() {
        INTENT
            if !tx
                .query_row("SELECT EXISTS(SELECT 1 FROM sync_upload_v2)", [], |r| {
                    r.get::<_, bool>(0)
                })
                .map_err(err)? =>
        {
            // Keep the old positional layout, including the trailing columns.
            tx.execute_batch("DROP INDEX sync_one_prepared_upload;
                ALTER TABLE sync_upload_v2 DROP COLUMN receipt;
                ALTER TABLE sync_upload_v2 DROP COLUMN state;
                ALTER TABLE sync_upload_v2 DROP COLUMN data;
                ALTER TABLE sync_upload_v2 ADD COLUMN data TEXT NOT NULL CHECK(json_valid(rtrim(data)));
                ALTER TABLE sync_upload_v2 ADD COLUMN state TEXT NOT NULL CHECK(state IN ('prepared','terminal'));
                ALTER TABLE sync_upload_v2 ADD COLUMN receipt TEXT CHECK(receipt IS NULL OR json_valid(receipt));
                CREATE UNIQUE INDEX sync_one_prepared_upload ON sync_upload_v2(state) WHERE state='prepared';").map_err(err)?;
        }
        SLOT if !tx
            .query_row("SELECT EXISTS(SELECT 1 FROM delivery_slot)", [], |r| {
                r.get::<_, bool>(0)
            })
            .map_err(err)? =>
        {
            tx.execute_batch("ALTER TABLE delivery_slot DROP COLUMN data;
                ALTER TABLE delivery_slot ADD COLUMN data TEXT NOT NULL CHECK(json_valid(rtrim(data)));").map_err(err)?;
        }
        _ => {}
    }
    Ok(())
}

fn persist(
    tx: &Transaction<'_>,
    table: &str,
    sql: &str,
    key: &str,
    payload: usize,
    value: &impl Serialize,
) -> Result<()> {
    // The candidate can be much larger than its compressed ciphertext.
    // Bound the small-record buffer by the serialized size, too.
    const INLINE: usize = 1024 * 1024;
    if payload < INLINE {
        let mut bytes = Vec::new();
        let mut bounded = Inline(&mut bytes, INLINE);
        match serde_json::to_writer(&mut bounded, value) {
            Ok(()) => {
                let text = String::from_utf8(bytes).map_err(err)?;
                #[cfg(feature = "test-support")]
                crate::test_support::sync_metrics::count("record_write_bytes", text.len());
                tx.execute(sql, params![key, text]).map_err(err)?;
                return Ok(());
            }
            Err(e) if e.io_error_kind() == Some(io::ErrorKind::WriteZero) => {}
            Err(e) => return Err(err(e)),
        }
    }
    upgrade_empty(tx, table)?;
    // Incremental I/O works on unindexed TEXT too. Reserve a valid JSON
    // scalar padded to the exact UTF-8 length. Only these two typed records
    // are written here, and only inside their existing write transaction.
    // A failure must roll back the reservation along with the sequence.
    let mut size = Size(0);
    serde_json::to_writer(&mut size, value).map_err(err)?;
    #[cfg(feature = "test-support")]
    crate::test_support::sync_metrics::count("record_write_bytes", size.0);
    // Generate the exact-sized valid placeholder in SQLite. A host TEXT
    // binding would simultaneously allocate a second full record in Rust.
    // Only the three private statements above reach this function.
    let reserve = sql.replace("?2", "printf('%-*s',?2,'null')");
    if size.0 < 4 || tx.execute(&reserve, params![key, i64::try_from(size.0).map_err(err)?]).map_err(err)? != 1 {
        return Err("Missing durable sync record.".into());
    }
    let lookup = match table {
        "sync_upload_v2" => "SELECT rowid FROM sync_upload_v2 WHERE operation_id=?1",
        "delivery_slot" => "SELECT rowid FROM delivery_slot WHERE account_id=?1",
        _ => unreachable!(),
    };
    let row = tx.query_row(lookup, [key], |r| r.get(0)).map_err(err)?;
    let mut column = tx
        .blob_open("main", table, "data", row, false)
        .map_err(err)?;
    if column.len() != size.0 {
        return Err("Failed to reserve the complete sync record.".into());
    }
    {
        let mut writer = BufWriter::with_capacity(CHUNK, &mut column);
        serde_json::to_writer(&mut writer, value).map_err(err)?;
        writer.flush().map_err(err)?;
    }
    if column.stream_position().map_err(err)? != size.0 as u64 {
        return Err("Incomplete durable sync record.".into());
    }
    column.close().map_err(err)
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_comparison_handles_short_reads_and_both_length_mismatches() {
        let value = "🪶".repeat(200);
        let text = serde_json::to_vec(&value).unwrap();
        assert!(compare(BufReader::with_capacity(7, &text[..]), &value).unwrap());
        assert!(!compare(&text[..text.len() - 1], &value).unwrap());
        let mut longer = text;
        longer.push(b' ');
        assert!(!compare(&longer[..], &value).unwrap());
    }

    #[test]
    fn lazy_upgrade_keeps_pending_rows_guards_and_transaction_boundaries() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE sync_upload_v2(operation_id TEXT PRIMARY KEY, data TEXT NOT NULL CHECK(json_valid(data)), state TEXT NOT NULL CHECK(state IN ('prepared','terminal')), receipt TEXT CHECK(receipt IS NULL OR json_valid(receipt)));
            CREATE UNIQUE INDEX sync_one_prepared_upload ON sync_upload_v2(state) WHERE state='prepared';
            CREATE TABLE delivery_slot(account_id TEXT PRIMARY KEY,data TEXT NOT NULL CHECK(json_valid(data)));
            CREATE TRIGGER protect BEFORE INSERT ON sync_upload_v2 WHEN NEW.operation_id='retired' BEGIN SELECT RAISE(ABORT,'closed'); END;
            INSERT INTO sync_upload_v2 VALUES('op','{}','terminal','{}');
            INSERT INTO delivery_slot VALUES('other-account','{}');").unwrap();
        fn optimized(db: &Connection, table: &str) -> bool {
            db.query_row(
                "SELECT instr(sql,'rtrim(data)')>0 FROM sqlite_schema WHERE name=?1",
                [table],
                |r| r.get(0),
            )
            .unwrap()
        }
        let upgrade = |db: &mut Connection, commit: bool| {
            let tx = db
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .unwrap();
            upgrade_empty(&tx, "sync_upload_v2").unwrap();
            upgrade_empty(&tx, "delivery_slot").unwrap();
            if commit {
                tx.commit().unwrap();
            }
        };
        upgrade(&mut db, true);
        assert!(!optimized(&db, "sync_upload_v2") && !optimized(&db, "delivery_slot"));
        assert_eq!(
            db.execute(
                "DELETE FROM sync_upload_v2 WHERE operation_id='op' AND data='{}' AND receipt='{}'",
                []
            )
            .unwrap(),
            1
        );
        assert_eq!(
            db.execute(
                "DELETE FROM delivery_slot WHERE account_id='other-account' AND data='{}'",
                []
            )
            .unwrap(),
            1
        );
        upgrade(&mut db, false);
        assert!(!optimized(&db, "sync_upload_v2") && !optimized(&db, "delivery_slot"));
        upgrade(&mut db, true);
        assert!(optimized(&db, "sync_upload_v2") && optimized(&db, "delivery_slot"));
        assert!(db
            .execute(
                "INSERT INTO sync_upload_v2 VALUES('retired','{}','prepared',NULL)",
                []
            )
            .is_err());
        assert!(db
            .execute(
                "INSERT INTO sync_upload_v2 VALUES('op','{   ','prepared',NULL)",
                []
            )
            .is_err());
        assert!(db
            .execute("INSERT INTO delivery_slot VALUES('a','{}x ')", [])
            .is_err());
        db.execute(
            "INSERT INTO sync_upload_v2 VALUES('one','{}   ','prepared',NULL)",
            [],
        )
        .unwrap();
        assert!(db
            .execute(
                "INSERT INTO sync_upload_v2 VALUES('two','{}','prepared',NULL)",
                []
            )
            .is_err());
        db.execute("INSERT INTO delivery_slot VALUES('account','{}')", [])
            .unwrap();
        assert_eq!(
            db.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "ok"
        );
    }
}
