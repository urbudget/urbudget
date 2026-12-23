//! The storage version fences a cold opener. These guards cover every
//! existing table, including session, personal and recovery state, for
//! writers which had the file open before the upgrade.
use super::*;
use std::collections::BTreeMap;

pub(crate) fn tables(c: &Connection) -> Result<Vec<String>> {
    let mut q = c.prepare("SELECT name FROM sqlite_schema WHERE type='table' AND name NOT GLOB 'sqlite_*' ORDER BY name").map_err(err)?;
    let tables = q
        .query_map([], |r| r.get(0))
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<String>>>()
        .map_err(err)?;
    ensure(
        tables
            .iter()
            .all(|name| name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')),
    )?;
    Ok(tables)
}

fn definitions(c: &Connection) -> Result<BTreeMap<String, String>> {
    let mut guards = BTreeMap::new();
    for table in tables(c)? {
        for verb in ["INSERT", "UPDATE", "DELETE"] {
            let name = format!("confirmed_guard_{table}_{verb}");
            let rule = match (table.as_str(), verb) {
                ("sync_received", _) | ("sync_confirmed_step", "UPDATE") => "1",
                ("sync_confirmed_checkpoint", _) | ("sync_confirmed_step", "DELETE") => {
                    "EXISTS(SELECT 1 FROM sync_confirmed_head)"
                }
                ("sync_confirmed_step", "INSERT") => concat!(
                    "NOT EXISTS(SELECT 1 FROM sync_confirmed_head WHERE id=1 ",
                    "AND json_extract(data,'$.generation')=NEW.generation ",
                    "AND json_extract(data,'$.steps')+1=NEW.seq ",
                    "AND json_extract(data,'$.tip')=NEW.parent) ",
                    "OR EXISTS(SELECT 1 FROM sync_confirmed_step WHERE seq=NEW.seq)"
                ),
                _ => "0",
            };
            let sql = format!(
                "CREATE TRIGGER {name} BEFORE {verb} ON {table} WHEN \
                 urbudget_storage_protocol() IS NOT {WRITER} OR ({rule}) \
                 BEGIN SELECT RAISE(ABORT,'Incompatible confirmed history write'); END"
            );
            guards.insert(name, sql);
        }
    }
    Ok(guards)
}

pub(super) fn verify(c: &Connection) -> Result<()> {
    ensure(!has_table(c, "sync_binding_v2")? && action_writer_installed(c)?)?;
    if has_table(c, "sync_received")? {
        ensure(
            !c.query_row("SELECT EXISTS(SELECT 1 FROM sync_received)", [], |r| {
                r.get::<_, bool>(0)
            })
            .map_err(err)?,
        )?;
    }
    let mut q = c.prepare("SELECT name,sql FROM sqlite_schema WHERE type='trigger' AND name GLOB 'confirmed_guard_*'").map_err(err)?;
    let found = q
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(err)?
        .collect::<rusqlite::Result<BTreeMap<String, String>>>()
        .map_err(err)?;
    ensure(found == definitions(c)?)
}

#[cfg(any(test, feature = "history-qa"))]
pub(super) fn change(c: &Connection, install: bool) -> Result<()> {
    for (name, sql) in definitions(c)? {
        if install {
            c.execute_batch(&sql)
        } else {
            c.execute_batch(&format!("DROP TRIGGER {name}"))
        }
        .map_err(err)?;
    }
    Ok(())
}
