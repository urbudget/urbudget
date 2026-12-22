//! Keep the exact TEXT records older installations use for interrupted uploads.
//! SQLite's JSON parser otherwise builds a node per ciphertext byte while Rust
//! and SQLite also hold full copies of the serialized record.
use super::{Result, UploadIntent};
use crate::budgets::DeliverySlot;
use rusqlite::{params, Transaction};
use serde::Serialize;
use std::io::{self, BufWriter, Seek, Write};

pub(super) fn matches(bytes: &[u8], value: &impl Serialize) -> bool {
    struct Compare<'a>(&'a [u8]);
    impl Write for Compare<'_> {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0 = self.0.strip_prefix(buf).ok_or(io::ErrorKind::InvalidData)?;
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut compare = Compare(bytes);
    serde_json::to_writer(&mut compare, value).is_ok() && compare.0.is_empty()
}

// Acknowledgement already owns the write transaction. The record cannot
// change between the row lookup and the incremental read. Keep a small row
// on the ordinary borrowed path and avoid materializing a large JSON array
// just before we write its accepted ledger.
pub(super) fn for_receipt(tx: &Transaction<'_>, row: &rusqlite::Row<'_>) -> Result<UploadIntent> {
    if !matches!(
        row.get_ref(0).map_err(err)?,
        rusqlite::types::ValueRef::Null
    ) {
        return super::json_column(row);
    }
    let id: i64 = row.get(3).map_err(err)?;
    let mut column = tx
        .blob_open("main", "sync_upload_v2", "data", id, true)
        .map_err(err)?;
    let reader = std::io::BufReader::with_capacity(64 * 1024, &mut column);
    serde_json::from_reader(reader).map_err(err)
}

pub(super) fn intent(tx: &Transaction<'_>, value: &UploadIntent) -> Result<()> {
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

fn persist(
    tx: &Transaction<'_>,
    table: &str,
    sql: &str,
    key: &str,
    payload: usize,
    value: &impl Serialize,
) -> Result<()> {
    if payload < 1024 * 1024 {
        let text = serde_json::to_string(value).map_err(err)?;
        tx.execute(sql, params![key, text]).map_err(err)?;
        return Ok(());
    }
    // Incremental I/O works on unindexed TEXT too. Reserve a valid JSON
    // scalar padded to the exact UTF-8 length. Only these two typed records
    // are written here, and only inside their existing write transaction.
    // A failure must roll back the reservation along with the sequence.
    let mut size = Size(0);
    serde_json::to_writer(&mut size, value).map_err(err)?;
    // Bind separately so that the temporary padding is gone before
    // SQLite builds its record. RETURNING on an UPDATE also retains the old
    // record, so look up the row by its unique key under the same lock.
    {
        let mut st = tx.prepare(sql).map_err(err)?;
        st.raw_bind_parameter(1, key).map_err(err)?;
        let mut padding = String::new();
        padding.try_reserve_exact(size.0).map_err(err)?;
        padding.push_str("null");
        padding.extend(std::iter::repeat_n(
            ' ',
            size.0.checked_sub(4).ok_or("Invalid sync record length.")?,
        ));
        st.raw_bind_parameter(2, padding).map_err(err)?;
        if st.raw_execute().map_err(err)? != 1 {
            return Err("Missing durable sync record.".into());
        }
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
        let mut writer = BufWriter::with_capacity(64 * 1024, &mut column);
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
