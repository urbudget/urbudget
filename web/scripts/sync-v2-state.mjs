// Read-only diagnostics for the same SQLite format on every native platform.
// Only expose counters, opaque edit IDs and delivery state.
import { DatabaseSync } from "node:sqlite";
import { execFileSync } from "node:child_process";
import { fileURLToPath, pathToFileURL } from "node:url";

// Older journals predate the executor's transaction summary.
function legacyTransactions(action) {
  return [action, ...(action.then ?? [])].some(
    (op) =>
      op.create?.length ||
      op.patch?.transactions ||
      Object.keys(op.transactions ?? {}).length ||
      Object.keys(op.legs ?? {}).length,
  );
}

function describe({ rawTrace, ...row }) {
  const details = JSON.parse(rawTrace ?? "{}");
  // The trace contains private row paths. Only expose their counts
  // and the opaque IDs involved in this particular operation.
  const operations = (details.operations ?? []).map((op, index) => {
    const written = op.written ?? [];
    return {
      ordinal: op.ordinal ?? index,
      kind: op.kind ?? "legacy",
      targets: written.length,
      outcome: op.reason ?? "applied",
      previousWriters: [
        ...new Set(
          written.map((key) => details.before?.[key]).filter(Boolean),
        ),
      ],
      writers: [
        ...new Set(
          written.map((key) => details.after?.[key]).filter(Boolean),
        ),
      ],
    };
  });
  // A receipt past a missing version records the sender's preview.
  // Catch-up advances the cursor without rewriting historical traces.
  return {
    ...row,
    provisional: row.outcome === "awaiting gap" || row.outcome === "frozen",
    source: details.source,
    blockers: details.blockers ?? [],
    operations: operations.length,
    details: operations,
  };
}

// Stage 6.5 leaves a catch-up marker for older apps. Only a complete
// chain anchored to the checkpoint represents already-applied pages.
// Keep a real delivery gap visible, including on pre-6.5 databases.
function receivedThrough(db, summary) {
  if (!db.prepare("PRAGMA table_info(sync_received)").get()) return;
  const rows = db.prepare(`
    SELECT revision,parent,version,length(body) AS bytes
    FROM sync_received ORDER BY revision LIMIT 32`).all();
  if (!rows.length) return;
  let { appliedThrough: version, checkpointRevision: revision } = summary;
  let bytes = 0;
  for (const row of rows) {
    if (rows.length > 31 || (bytes += row.bytes) > 8 * 1024 * 1024 ||
        row.parent !== version || !Number.isSafeInteger(revision) ||
        row.revision !== revision + 1 ||
        !/^(0|[1-9][0-9]*)$/.test(version) || !/^[1-9][0-9]*$/.test(row.version) ||
        BigInt(row.version) <= BigInt(version) || BigInt(row.version) - BigInt(version) > 31n) {
      throw Error("Incomplete received sync history.");
    }
    ({ version, revision } = row);
  }
  if (version !== summary.fetchThrough || revision !== summary.revision) {
    throw Error("Received sync history differs from its catch-up marker or local revision.");
  }
  summary.appliedThrough = version;
  summary.fetchThrough = null;
}

// The Rust reader validates the entire chain. Do not reimplement its
// checksums here or display an unverified head as the applied version.
function confirmedCounters(path) {
  const suffix = process.platform === "win32" ? ".exe" : "";
  const program = process.env.SYNC_QA_LOCAL_BINARY ?? fileURLToPath(
    new URL("../../crates/target/debug/examples/sync_qa" + suffix, import.meta.url),
  );
  try {
    const text = execFileSync(program, ["confirmed-counters", path], {
      encoding: "utf8", stdio: ["ignore", "pipe", "pipe"],
    });
    return JSON.parse(text);
  } catch {
    throw Error("Cannot verify confirmed history. Use a matching sync_qa build and preserve the file.");
  }
}

export function syncState(path, editId = null) {
  const db = new DatabaseSync(path, { readOnly: true });
  try {
    db.exec("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF");
    const stamp = () => db.prepare("PRAGMA data_version").get().data_version;
    const before = stamp();
    db.exec("BEGIN");
    const version = db.prepare("PRAGMA user_version").get().user_version;
    const history = Boolean(db.prepare(
      "SELECT 1 FROM sqlite_schema WHERE name GLOB 'sync_confirmed_*'",
    ).get());
    if (version > 6 || history !== (version === 6))
      throw Error("Unsupported or incomplete sync storage.");
    const legacy = history ? "" : "LEFT JOIN sync_binding_v2 b ON b.id=m.id";
    const summary = db
      .prepare(
        `
      SELECT m.revision, l.dirty, l.blocked, l.retired,
        ${history ? "" : `json_extract(b.data,'$.remoteVersion') AS appliedThrough,
        json_extract(b.data,'$.acknowledgedLocalRevision') AS checkpointRevision,`}
        g.through AS fetchThrough,
        (SELECT COUNT(*) FROM editor_checkpoints) AS editorCheckpoints,
        (SELECT COUNT(*) FROM sync_authored) AS queued,
        (SELECT MIN(revision) FROM sync_authored) AS firstQueued,
        (SELECT MAX(revision) FROM sync_authored) AS lastQueued,
        json_extract(u.data,'$.localRevision') AS frozenThrough,
        json_extract(u.data,'$.expectedVersion') AS preparedFrom
      FROM metadata m JOIN sync_local_state l ON l.id=m.id
        ${legacy}
        LEFT JOIN sync_catchup g ON g.id=m.id
        LEFT JOIN sync_upload_v2 u ON u.state='prepared'
      WHERE m.id=1`,
      )
      .get();
    if (!summary) throw Error("No budget metadata.");
    if (history) Object.assign(summary, confirmedCounters(path));
    else receivedThrough(db, summary);
    delete summary.checkpointRevision;
    const recent = db
      .prepare(
        `
      SELECT revision, length(body) AS bytes,
        json_extract(CAST(body AS TEXT),'$.action.version') AS format,
        json_extract(CAST(body AS TEXT),'$.action.actionId') AS editId,
        json_type(CAST(body AS TEXT),'$.action.requires') IS NOT NULL AS conditional,
        json_extract(CAST(body AS TEXT),'$.editsTransactions') AS editsTransactions,
        CASE WHEN json_type(CAST(body AS TEXT),'$.editsTransactions') IS NULL
          THEN json_extract(CAST(body AS TEXT),'$.action') END AS legacy
      FROM sync_authored WHERE (?1 IS NULL OR json_extract(CAST(body AS TEXT),'$.action.actionId')=?1)
      ORDER BY revision DESC LIMIT 10`,
      )
      .all({ "?1": editId })
      .map(({ legacy, ...row }) => ({
        ...row,
        editsTransactions:
          row.editsTransactions ??
          Number(legacyTransactions(JSON.parse(legacy ?? "{}"))),
      }));
    let next = "No outstanding local writes";
    if (summary.blocked || summary.retired)
      next = "Check the budget binding and app version";
    else if (summary.frozenThrough != null)
      next = "Resolve the saved request using its original receipt";
    else if (summary.fetchThrough != null)
      next = "Fetch missing pages before advancing the applied cursor";
    else if (summary.queued) next = "Publish queued edits";
    else if (summary.dirty) next = "Check enrollment or initial publication";
    const columns = db.prepare("PRAGMA table_info(sync_edit_log)").all();
    const trace = columns.some((col) => col.name === "trace")
      ? "CAST(trace AS TEXT) AS rawTrace,"
      : "NULL AS rawTrace,";
    const outcomes = columns.length
      ? db
          .prepare(
            `SELECT edit_id AS editId, revision, version, ordinal, outcome, path_count AS targets,
          ${trace} recovery IS NOT NULL AS recoverable FROM sync_edit_log
          WHERE (?1 IS NULL OR edit_id=?1) ORDER BY rowid DESC LIMIT 10`,
          )
          .all({ "?1": editId })
          .map(describe)
      : [];
    // A frozen execution is a prediction until its exact receipt arrives.
    // Do not return the body, reversal, raw paths, fingerprints or field data.
    const frozen = summary.frozenThrough != null && db.prepare("PRAGMA table_info(sync_execution)").all().length
      ? db.prepare(`
          SELECT json_extract(r.value,'$.id') AS editId, r.key AS ordinal,
            json_extract(r.value,'$.trace') AS rawTrace,
            json_extract(r.value,'$.count') AS targets, 'frozen' AS outcome
          FROM sync_execution x JOIN sync_upload_v2 u ON x.operation_id=u.operation_id
          JOIN json_each(CAST(x.body AS TEXT),
            CASE json_type(u.data,'$.candidate')
              WHEN 'text' THEN '$.execution.results' ELSE '$.results' END) r
          WHERE u.state='prepared' AND (?1 IS NULL OR json_extract(r.value,'$.id')=?1)
          ORDER BY r.key DESC LIMIT 10`).all({ "?1": editId }).map(describe)
      : [];
    if (history) {
      // The helper opened its own SQLite snapshot. Reject racing commits,
      // even if the value of the financial revision did not change.
      db.exec("COMMIT");
      if (stamp() !== before) throw Error("Sync state changed. Retry the diagnostic.");
      next = "This build can only read confirmed history";
    }
    return { ...summary, next, recent, frozen, outcomes };
  } finally {
    db.close();
  }
}

if (
  process.argv[1] &&
  pathToFileURL(process.argv[1]).href === import.meta.url
) {
  if (![3, 4].includes(process.argv.length))
    throw Error(
      "Usage: node web/scripts/sync-v2-state.mjs path/to/budget.sqlite3 [edit-id]",
    );
  console.log(
    JSON.stringify(syncState(process.argv[2], process.argv[3]), null, 2),
  );
}
