package app.urbudget.nativeapp.search

import org.json.JSONArray
import org.json.JSONObject
import java.util.Base64

/**
 * The register's reads on the shared matcher (Request 57, register contract section 3): one
 * prepared index per budget revision (`register_prepare`), a query per keystroke against it
 * (`register_query`), released when the revision moves on, the budget is switched or closed, or the
 * app has been away too long (`register_release`).
 *
 * The previous revision's handle answers until the next one has, then goes: the register never
 * waits on a prepare to show what it had. An unknown handle (`REGISTER_NO_INDEX:`) prepares again.
 */
class RegisterReads(private val service: SearchService) {
    /** A prepared index: its handle and the receipt and schedule ids its bitsets are over, in index order. */
    class Prepared(val handle: String, val revision: String, val ids: List<String>, val schedules: List<String>)

    /** What a query matched: receipts and their matching lines (`{txid: ordinals}`), schedules the same. */
    class Matches(
        val handle: String, val revision: String, val count: Int, val receivingRows: Int, val members: Set<String>, val lines: Map<String, List<Int>>,
        val scheduleMembers: Set<String>, val scheduleLines: Map<String, List<Int>>,
    ) {
        /** Line keys as the engine writes them: `{txid}:{ordinal}`. */
        fun lineKeys(id: String): List<String> = lines[id].orEmpty().map { "$id:$it" }
    }

    private var current: Prepared? = null
    private var previous: Prepared? = null
    /** False once the engine has said it has no register reads (a build before the matcher): the register matches on its own. */
    @Volatile var available: Boolean = true
        private set

    /** The handles still held, oldest first (for tests and the release on close). */
    val handles: List<String> @Synchronized get() = listOfNotNull(previous?.handle, current?.handle)

    /** The index for [revision]: the one prepared already, or a new one (the last stays until this answers). */
    @Synchronized
    fun prepared(revision: String): Prepared {
        current?.takeIf { it.revision == revision }?.let { return it }
        val reply = call("register_prepare", JSONObject().apply { if (revision.isNotEmpty()) put("expectedToken", revision) }) as JSONObject
        val made = Prepared(reply.getString("handle"), reply.optString("revision", revision), strings(reply.optJSONArray("ids")), strings(reply.optJSONArray("schedules")))
        previous?.let { release(it.handle) }
        previous = current
        current = made
        return made
    }

    /**
     * Runs [query] (the wire form, RegisterQueries) on [account]'s side (`""` for all) as of [today].
     * Null when the engine has no register reads; throws the engine's message otherwise.
     */
    fun matches(revision: String, query: JSONObject, account: String, today: String): Matches? {
        if (!available) return null
        return try {
            run(prepared(revision), query, account, today)
        } catch (gone: IllegalStateException) {
            if (!gone.message.orEmpty().startsWith(NO_INDEX)) throw gone
            synchronized(this) { if (current?.revision == revision) current = null }
            run(prepared(revision), query, account, today)
        } catch (missing: UnsupportedOperationException) {
            available = false
            null
        }
    }

    private fun run(index: Prepared, query: JSONObject, account: String, today: String): Matches {
        val reply = call("register_query", JSONObject().put("handle", index.handle).put("query", query).put("account", account).put("today", today)) as JSONObject
        // The answer for the newest revision lets the one before it go.
        synchronized(this) { previous?.takeIf { current === index }?.let { release(it.handle); previous = null } }
        return Matches(
            handle = index.handle, revision = index.revision, count = reply.optInt("count"), receivingRows = reply.optInt("receivingRows"),
            members = RegisterBits.members(reply.optString("members"), index.ids), lines = lines(reply.optJSONObject("lines"), index.ids),
            scheduleMembers = RegisterBits.members(reply.optString("scheduleMembers"), index.schedules),
            scheduleLines = lines(reply.optJSONObject("scheduleLines"), index.schedules),
        )
    }

    /** Lets every index go: the budget was switched or closed, or search and the register expired in the background. */
    @Synchronized
    fun releaseAll() {
        listOfNotNull(previous, current).forEach { release(it.handle) }
        previous = null; current = null
    }

    private fun release(handle: String) { runCatching { service.call("register_release", JSONObject().put("handle", handle)) } }

    private fun call(method: String, params: JSONObject): Any? = try {
        service.call(method, params)
    } catch (failure: Exception) {
        val message = failure.message.orEmpty()
        when {
            message.contains("Unknown native service command") -> throw UnsupportedOperationException(message)
            else -> throw IllegalStateException(message, failure)
        }
    }

    companion object {
        const val NO_INDEX = "REGISTER_NO_INDEX:"
        const val BAD_QUERY = "REGISTER_BAD_QUERY:"

        private fun strings(array: JSONArray?) = (0 until (array?.length() ?: 0)).map { array!!.optString(it) }

        /** `{index: ordinals}` as `{id: ordinals}`. */
        fun lines(json: JSONObject?, ids: List<String>): Map<String, List<Int>> {
            if (json == null) return emptyMap()
            val out = LinkedHashMap<String, List<Int>>()
            json.keys().forEach { key ->
                val id = key.toIntOrNull()?.let(ids::getOrNull) ?: return@forEach
                val ordinals = json.optJSONArray(key) ?: return@forEach
                out[id] = (0 until ordinals.length()).map { ordinals.optInt(it) }
            }
            return out
        }
    }
}

/** The matcher's membership bitsets: base64, least significant bit first in each byte; bit i is ids[i]. */
object RegisterBits {
    fun members(base64: String, ids: List<String>): Set<String> {
        if (base64.isEmpty()) return emptySet()
        val bytes = Base64.getDecoder().decode(base64)
        val out = LinkedHashSet<String>()
        for (i in ids.indices) {
            val byte = bytes.getOrNull(i / 8)?.toInt() ?: break
            if (byte shr (i % 8) and 1 == 1) out.add(ids[i])
        }
        return out
    }

    /** The bitset of [indexes] over [size] ids (the double's, and tests'). */
    fun encode(indexes: Collection<Int>, size: Int): String {
        val bytes = ByteArray((size + 7) / 8)
        indexes.forEach { i -> bytes[i / 8] = (bytes[i / 8].toInt() or (1 shl (i % 8))).toByte() }
        return Base64.getEncoder().encodeToString(bytes)
    }
}

/**
 * The register's reads for the open budget: one [RegisterReads] at a time, let go with every index it
 * held when another budget opens or the app closes it ([close]).
 */
object RegisterReadsHolder {
    private var budget: String? = null
    private var reads: RegisterReads? = null

    /** The engine's own unless a test or the debug double put one in [SearchBackends]. */
    @Volatile var native: SearchService? = null

    @Synchronized
    fun of(budget: String?): RegisterReads? {
        val service = SearchBackends.override ?: native ?: return null
        if (budget == null) { close(); return null }
        if (budget != this.budget) { close(); this.budget = budget; reads = RegisterReads(service) }
        return reads
    }

    @Synchronized
    fun close() { reads?.releaseAll(); reads = null; budget = null }
}
