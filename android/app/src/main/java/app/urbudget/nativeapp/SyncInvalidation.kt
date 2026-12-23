package app.urbudget.nativeapp

import org.json.JSONObject

/** Explicit opens, legacy reports, access changes and library switches need a snapshot. */
internal fun syncRefreshRevision(report: JSONObject, library: JSONObject, from: String?): String? {
    val id = library.optString("activeId")
    if (id.isBlank() || from?.startsWith("$id:") != true || (report.optJSONArray("accessChanges")?.length() ?: 0) != 0) return null
    val changes = report.optJSONArray("changedBudgets") ?: return null
    val to = (0 until changes.length()).map(changes::getJSONObject).firstOrNull { it.optString("id") == id }
        ?.optString("revision") ?: report.optString("activeRevision")
    return to.takeIf { it.startsWith("$id:") && it != from }
}

/** Resolve the current displayed path at completion; never reuse the identity from before sync. */
internal fun syncInvalidatesActive(report: JSONObject, library: JSONObject, identity: String?, revision: String?): Boolean {
    val entries = library.getJSONArray("entries")
    val rows = (0 until entries.length()).map(entries::getJSONObject)
    val active = rows.firstOrNull { it.optString("id") == library.optString("activeId") }
    val activePath = active?.optString("path")?.ifBlank { null }
    if (activePath != identity) return true
    report.optJSONArray("accessChanges")?.let { rows ->
        if (active != null && (0 until rows.length()).any { rows.getJSONObject(it).optString("id") == active.optString("id") }) return true
    }
    if (!report.has("changedBudgets")) return report.optBoolean("openChanged")
    val id = rows.firstOrNull { it.optString("path") == identity }?.optString("id") ?: return false
    if (revision?.startsWith("$id:") == true) {
        val observed = report.optString("activeRevision")
        if (observed.startsWith("$id:") && observed != revision) return true
    }
    val changes = report.optJSONArray("changedBudgets") ?: return false
    return (0 until changes.length()).map(changes::getJSONObject).any {
        it.optString("id") == id && (it.optString("revision").isBlank() || it.optString("revision") != revision)
    }
}

/**
 * Whether a sync pass runs: whenever someone is signed in. A locked account still reconciles the
 * catalog, and one still on protocol 1 syncs nothing and says why, or syncs once another device
 * moved it to the new sync (sync.rs `held_back`).
 */
internal fun syncCanReconcile(status: JSONObject): Boolean =
    status.optJSONObject("sync") != null && !status.isNull("email") && status.optString("email").isNotBlank()

/** Background work is the new sync's: signed-out and private users, and protocol 1, need no persistent worker. */
internal fun syncBackgroundEligible(status: JSONObject): Boolean = syncCanReconcile(status) &&
    status.optJSONObject("sync")?.let { it.optInt("protocol") == 2 && it.optBoolean("enabled") } == true

/** A v1 account urbudget.app will move to the new sync (sync.rs `Status::upgrade_available`). */
internal fun syncMoveOffered(status: JSONObject?): Boolean {
    val signedIn = status ?: return false
    val sync = signedIn.optJSONObject("sync") ?: return false
    return !signedIn.isNull("email") && signedIn.optString("email").isNotBlank() &&
        sync.optInt("protocol", 1) != 2 && sync.optBoolean("upgradeAvailable")
}

/** Moving asks for the passphrase only when this device has no saved key that opens the account. */
internal fun syncMoveNeedsPassphrase(status: JSONObject?): Boolean =
    status?.optJSONObject("sync")?.optBoolean("upgradeNeedsPassphrase") == true

/** `sync_upgrade`'s parameters: the passphrase only when it's needed. */
internal fun syncMoveParams(status: JSONObject?, passphrase: String): JSONObject =
    JSONObject().also { if (syncMoveNeedsPassphrase(status)) it.put("passphrase", passphrase) }
