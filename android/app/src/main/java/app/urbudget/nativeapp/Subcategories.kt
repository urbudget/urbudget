package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject

/*
 * Subcategories, as crates/urbudget-core/src/subcategories.rs reads them (Request 35): optional
 * detail under an ordinary category, kept in the budget's `subcategories` list, with a line's
 * choice in its split's `subcategoryId`. Money stays the parent's. The engine checks every write;
 * this reads. Unknown fields travel untouched: the budget stays JSON (BudgetPatch.kt).
 */

/** One definition. `archived`: kept on past lines and schedules, not offered for new ones. */
data class Subcategory(val id: String, val categoryId: String, val name: String, val archived: Boolean)

/** How a stored choice reads: none, a child of the line's category (archived or not), or one that
 * doesn't hold here, which counts as the parent's own spending and stays as it is. */
sealed interface SubcategoryResolution {
    object Plain : SubcategoryResolution
    data class Valid(val subcategory: Subcategory) : SubcategoryResolution
    data class Unavailable(val reason: Reason) : SubcategoryResolution
    enum class Reason { Unknown, Ambiguous, OtherParent, Ineligible }
}

/** Rust's `char::is_whitespace` (Unicode White_Space); Java's and Kotlin's own tests differ. */
private fun isWhiteSpace(c: Int) = when (c) {
    0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x20, 0x85, 0xA0, 0x1680, 0x2028, 0x2029, 0x202F, 0x205F, 0x3000 -> true
    else -> c in 0x2000..0x200A
}

/** How subcategory names compare within a category: white space runs as one space, trimmed,
 * lowercased (`subcategories::name_key`). Display keeps the name as typed. */
fun subcategoryNameKey(name: String): String {
    val words = ArrayList<String>()
    val word = StringBuilder()
    var i = 0
    while (i < name.length) {
        val c = name.codePointAt(i)
        if (isWhiteSpace(c)) {
            if (word.isNotEmpty()) { words.add(word.toString()); word.setLength(0) }
        } else word.appendCodePoint(c)
        i += Character.charCount(c)
    }
    if (word.isNotEmpty()) words.add(word.toString())
    return words.joinToString(" ").lowercase()
}

private fun JSONObject.stringAt(key: String): String? = if (isNull(key)) null else opt(key) as? String
private fun JSONArray?.objectList(): List<JSONObject> =
    if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }

/** Rust's account types (investments.rs `ACCOUNT_TYPES`), for the type an account states. */
private val STATED_TYPES = setOf(
    "checking", "savings", "cash", "creditCard", "lineOfCredit", "investment", "retirement", "property", "vehicle",
    "receivable", "otherAsset", "mortgage", "autoLoan", "studentLoan", "personalLoan", "medicalDebt", "otherDebt", "otherLiability",
)
private val INVESTED_TYPES = setOf("investment", "retirement", "otherAsset")

/** Rust orders ids by their UTF-8 bytes, which is code point order (not UTF-16's). */
private val byCodePoints = Comparator<String> { a, b ->
    val x = a.codePoints().toArray()
    val y = b.codePoints().toArray()
    for (i in 0 until minOf(x.size, y.size)) if (x[i] != y[i]) return@Comparator x[i].compareTo(y[i])
    x.size.compareTo(y.size)
}

/** Text isolated for right-to-left display: a name keeps its own direction inside a path. */
fun isolate(text: String) = "\u2068$text\u2069"

/** A path as the app shows it, "Food & Drinks › Coffee", each name isolated. */
fun subcategoryPath(category: String, subcategory: String): String = Words[R.string.subcategory_path, isolate(category), isolate(subcategory)]

/** Which lines under a category a filter means: all, the category's own spending (a child that doesn't
 * hold counts as its own) or one child. */
data class SubcategorySelector(val categoryId: String, val detail: Detail = Detail.All, val subcategoryId: String? = null) {
    enum class Detail { All, Plain, Child }
}

/** A budget's subcategories, indexed once per revision ([of]). */
class SubcategoryIndex(budget: JSONObject) {
    /** Every definition, in saved order. */
    val list: List<Subcategory> = budget.optJSONArray("subcategories").objectList().mapNotNull { d ->
        val id = d.stringAt("id") ?: return@mapNotNull null
        val categoryId = d.stringAt("categoryId") ?: return@mapNotNull null
        val name = d.stringAt("name") ?: return@mapNotNull null
        Subcategory(id, categoryId, name, d.optBoolean("archived", false))
    }
    private val counts: Map<String, Int> = list.groupingBy { it.id }.eachCount()
    private val byId: Map<String, Subcategory> = list.filter { counts[it.id] == 1 }.associateBy { it.id }
    private val byParent: Map<String, List<Subcategory>> = list.groupBy { it.categoryId }
    private val categoryNames = HashMap<String, String>()
    private val ordinary = HashSet<String>()
    private val onBudget = HashMap<String, Boolean>()
    private val invested: Set<String> by lazy {
        val valued = budget.optJSONArray("investments").objectList()
            .filter { (it.optJSONArray("values")?.length() ?: 0) > 0 }.mapNotNull { it.stringAt("accountId") }.toSet()
        budget.optJSONArray("accounts").objectList().filter { onBudget[it.stringAt("id")] == false }.filter { a ->
            val stated = a.stringAt("accountType")?.takeIf { it in STATED_TYPES }
                ?: a.optJSONObject("source")?.stringAt("type")?.takeIf { it in STATED_TYPES }
            a.stringAt("id") in valued || stated in INVESTED_TYPES
        }.mapNotNull { it.stringAt("id") }.toSet()
    }

    init {
        for (c in budget.optJSONArray("categories").objectList()) {
            val id = c.stringAt("id") ?: continue
            val name = c.stringAt("name") ?: ""
            categoryNames[id] = name
            val placeholder = id == "local-uncategorized" || name == "Uncategorized" || name == "Uncategorized Transactions"
            if (c.stringAt("paymentAccountId") == null && !placeholder) ordinary.add(id)
        }
        for (a in budget.optJSONArray("accounts").objectList()) {
            val id = a.stringAt("id") ?: continue
            onBudget[id] = a.stringAt("kind") != "tracking" && a.optBoolean("onBudget", true)
        }
    }

    /** The definition with this id, unless none or several have it. */
    fun get(id: String): Subcategory? = byId[id]
    /** A category's children that can be picked by id, archived ones included, in saved order. */
    fun children(categoryId: String): List<Subcategory> = byParent[categoryId].orEmpty().filter { byId[it.id] === it }
    /** Whether a category can have children: an existing, ordinary spending category. */
    fun canHaveChildren(categoryId: String?): Boolean = categoryId != null && categoryId in ordinary

    /** Whether a line can carry detail: category-backed spending or refunds with a budget side. A
     * transfer across the budget's edge counts on its budget side, unless the other is invested. */
    fun eligible(transaction: JSONObject, line: JSONObject): Boolean {
        if (!canHaveChildren(line.stringAt("categoryId"))) return false
        val account = transaction.stringAt("accountId") ?: return false
        return carries(account, line.stringAt("transferAccountId") ?: transaction.stringAt("transferAccountId"))
    }

    /** Whether a line of an ordinary category in [accountId], moving money to [transferAccountId] if any,
     * could carry detail: what an editor asks before offering subcategories. */
    fun carries(accountId: String, transferAccountId: String?): Boolean {
        val here = onBudget[accountId] ?: return false
        val peer = transferAccountId?.takeIf { it.isNotEmpty() } ?: return here
        val there = onBudget[peer] ?: return false
        return there != here && (if (here) peer else accountId) !in invested
    }

    /** The children a new choice may name: an ordinary category's active ones, in saved order. */
    fun activeChildren(categoryId: String?): List<Subcategory> =
        if (categoryId == null || !canHaveChildren(categoryId)) emptyList() else children(categoryId).filter { !it.archived }

    /** A subcategory's name as lists show it: same-named children of one parent (offline additions) get
     * their place in id order, "Coffee (2)", until one is renamed. */
    fun displayName(s: Subcategory): String {
        val key = subcategoryNameKey(s.name)
        val same = byParent[s.categoryId].orEmpty().count { subcategoryNameKey(it.name) == key }
        return if (same > 1) Words[R.string.subcategory_numbered, s.name, Money.count(ordinal(s).toLong())] else s.name
    }

    /** "Food & Drinks › Coffee", each name isolated for right-to-left text. */
    fun pathText(s: Subcategory): String = subcategoryPath(categoryNames[s.categoryId] ?: "", displayName(s))

    /** What a line shows for its category: its path when it carries a child that holds (archived ones
     * too: history keeps its label), else its category's name; null with no category. */
    fun lineName(transaction: JSONObject, line: JSONObject): String? {
        val parent = categoryNames[line.stringAt("categoryId") ?: return null] ?: return null
        return when (val found = resolve(transaction, line)) {
            is SubcategoryResolution.Valid -> subcategoryPath(parent, displayName(found.subcategory))
            else -> parent
        }
    }

    /** Which lines a filter, a report or a saved view means under a category, as Rust's
     * `subcategories::Selector` reads it (brief 08's filters use this). */
    fun matches(transaction: JSONObject, line: JSONObject, selector: SubcategorySelector): Boolean {
        if (line.stringAt("categoryId") != selector.categoryId) return false
        val child = (resolve(transaction, line) as? SubcategoryResolution.Valid)?.subcategory?.id
        return when (selector.detail) {
            SubcategorySelector.Detail.All -> true
            SubcategorySelector.Detail.Plain -> child == null
            SubcategorySelector.Detail.Child -> child != null && child == selector.subcategoryId
        }
    }

    /**
     * The child a saved line keeps from an editor's choice ([line] as it will be saved, its
     * `subcategoryId` the one chosen). A choice that holds is written; one the line can no longer carry
     * goes, unless it's [saved]'s own left as it was (stale data stays until changed on purpose). A
     * payee's suggestion ([activeOnly]) is written only while its child is active.
     */
    fun childToSave(transaction: JSONObject, line: JSONObject, saved: JSONObject?, activeOnly: Boolean = false): String? {
        val child = line.stringAt("subcategoryId")?.takeIf { it.isNotEmpty() } ?: return null
        if (saved != null && saved.stringAt("categoryId") == line.stringAt("categoryId") && saved.stringAt("subcategoryId") == child) return child
        val found = resolve(transaction, line) as? SubcategoryResolution.Valid ?: return null
        return if (activeOnly && found.subcategory.archived) null else child
    }

    private fun resolve(categoryId: String?, child: String?, canCarry: () -> Boolean): SubcategoryResolution {
        if (child == null) return SubcategoryResolution.Plain
        val count = counts[child] ?: 0
        if (count == 0) return SubcategoryResolution.Unavailable(SubcategoryResolution.Reason.Unknown)
        if (count > 1) return SubcategoryResolution.Unavailable(SubcategoryResolution.Reason.Ambiguous)
        val s = byId.getValue(child)
        if (s.categoryId != categoryId) return SubcategoryResolution.Unavailable(SubcategoryResolution.Reason.OtherParent)
        if (!canCarry()) return SubcategoryResolution.Unavailable(SubcategoryResolution.Reason.Ineligible)
        return SubcategoryResolution.Valid(s)
    }
    fun resolve(transaction: JSONObject, line: JSONObject): SubcategoryResolution =
        resolve(line.stringAt("categoryId"), line.stringAt("subcategoryId")) { eligible(transaction, line) }
    /** A saved payee's or payee rule's default. */
    fun resolveDefault(record: JSONObject): SubcategoryResolution {
        val category = record.stringAt("categoryId")
        return resolve(category, record.stringAt("subcategoryId")) { canHaveChildren(category) }
    }

    /** The parent's name and the child's, for display. */
    fun path(s: Subcategory): List<String> = listOf(categoryNames[s.categoryId] ?: "", s.name)
    /** 1, or its place in id order among same-named children of its parent (offline additions). */
    fun ordinal(s: Subcategory): Int {
        val key = subcategoryNameKey(s.name)
        val same = byParent[s.categoryId].orEmpty().filter { subcategoryNameKey(it.name) == key }.map { it.id }.sortedWith(byCodePoints)
        return same.indexOf(s.id) + 1
    }
    /** The child of [categoryId] named [name] as names compare, the first by id, archived included. */
    fun named(categoryId: String, name: String): Subcategory? {
        val key = subcategoryNameKey(name)
        return byParent[categoryId].orEmpty().filter { subcategoryNameKey(it.name) == key }.minWithOrNull(compareBy(byCodePoints) { it.id })
    }

    companion object {
        private var last: Pair<JSONObject, SubcategoryIndex>? = null
        /** The index of this budget revision: patches make a new budget object, so it's built once. */
        @Synchronized fun of(budget: JSONObject): SubcategoryIndex =
            last?.takeIf { it.first === budget }?.second ?: SubcategoryIndex(budget).also { last = budget to it }
    }
}
