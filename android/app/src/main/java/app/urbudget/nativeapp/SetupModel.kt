package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import java.util.Currency
import java.util.Locale
import java.util.UUID
import kotlin.math.abs

// The setup walkthrough's answers, and what this phone keeps about them (the desktop's setup.ts, the
// iPhone's Setup.swift): the draft of a budget that isn't made yet, and, for each budget, whether it
// shows the setup card and what was chosen on the last step. The engine builds the budget from the
// answers (setup.rs) and says what an open one still lacks (setup/open.rs); nothing here decides what
// a budget holds.

/** The walkthrough's steps: accounts, categories, what a month costs, giving the money its jobs, keeping it up to date. */
internal const val SETUP_STEPS = 5

/**
 * The formats a new budget starts in, settled on the first screen: its money is typed and written in
 * them before there's a budget to read them from.
 */
internal data class SetupFormat(val currency: String, val decimal: String = ".", val group: String = ",",
                                val symbol: String = Money.defaultSymbol(currency), val date: String = "iso") {
    val style get() = Money.Format(decimal, group, symbol, currency)

    /** Another currency: a symbol left where the old one puts it moves to where the new one does. */
    fun withCurrency(next: String) = copy(currency = next, symbol = if (symbol == Money.defaultSymbol(currency)) Money.defaultSymbol(next) else symbol)

    /** An amount as typed, in cents; null for a blank. Throws for one that doesn't read. */
    fun cents(text: String): Long? = if (text.isBlank()) null else Money.parse(text, currency, style)
    /** The same, with one that doesn't read counted as blank: for totals shown while typing, and for Skip setup. */
    fun loose(text: String): Long = runCatching { cents(text) }.getOrNull() ?: 0
    /**
     * An amount that has only a size: what's owed on a card, what a month costs, what comes in. Typed
     * with a minus (as spending shows as money out), it means the same.
     */
    fun size(text: String): Long = abs(loose(text))

    /** Cents as money, whatever Hide amounts says: for figures typed here, before there's a budget. */
    fun exact(cents: Long): String = Money.format(cents, currency, style)
    /** Cents as an amount field's text. */
    fun editable(cents: Long): String = Money.editable(cents, format = style)

    fun number(): JSONObject = JSONObject().put("decimal", decimal).put("group", group).put("symbol", symbol)

    companion object {
        /** The phone's own way of writing them, as a new budget's guess. Its region suggests the currency, whatever language the app is in. */
        fun local(locale: Locale = DeviceFormats.deviceLocale()): SetupFormat {
            val currency = runCatching { Currency.getInstance(locale).currencyCode }.getOrNull() ?: "SAR"
            val style = Money.starting(currency, locale)
            return SetupFormat(currency, style.decimal, style.group, style.symbol, DeviceFormats.dateFormat(locale))
        }

        /** The formats [saved] has: a budget's, or a kept draft's. */
        fun of(saved: JSONObject): SetupFormat {
            fun JSONObject.kept(key: String) = if (isNull(key)) null else optString(key)
            val currency = saved.kept("currency")?.ifBlank { null } ?: "SAR"
            val number = saved.optJSONObject("numberFormat")
            return SetupFormat(currency, number?.kept("decimal")?.takeIf { it in setOf(".", ",") } ?: ".", number?.kept("group") ?: ",",
                number?.kept("symbol")?.takeIf { it in setOf("before", "after", "none") } ?: Money.defaultSymbol(currency), saved.kept("dateFormat")?.ifBlank { null } ?: "iso")
        }
    }
}

/** An account as typed: the balance is text until it's saved. [key] tells one row from another on screen. */
internal data class SetupAccount(val name: String = "", val type: String = "checking", val balance: String = "",
                                 /** A card's balance is owed, unless it's a positive one: either way typed as its size. */ val positive: Boolean = false,
                                 val key: String = UUID.randomUUID().toString()) {
    val card get() = type == "creditCard"
    val named get() = name.isNotBlank()

    /** A card's balance typed (or pasted) with a minus means owed, and the minus goes. */
    fun typed(text: String): SetupAccount {
        val start = text.trimStart()
        return if (card && (start.startsWith("-") || start.startsWith("−"))) copy(balance = start.drop(1).trimStart(), positive = false) else copy(balance = text)
    }

    /** As the engine takes it: a card's balance is its size, with whether it's owed; others as typed. */
    fun answer(format: SetupFormat): JSONObject = JSONObject().put("name", name.trim()).put("type", type)
        .put("balance", if (card) format.size(balance) else format.loose(balance))
        .put("balanceMode", if (!card) "signed" else if (positive) "positive" else "owed")

    companion object {
        /** The types the first step offers; the account form has them all. */
        val TYPES = listOf("checking", "savings", "cash", "creditCard")
    }
}

/** What a category costs, as typed, for a month or for a year. */
internal data class SetupAmount(val text: String = "", val yearly: Boolean = false) {
    /** As a monthly target: a year's rounded up so twelve months cover it (setup.rs). */
    fun monthly(format: SetupFormat): Long = format.size(text).let { if (yearly) (it + 11) / 12 else it }
}

/** A category the walkthrough lists: [id] is "<group>.<category>" from 0 in a template, "+<n>" for an added one, or an open budget's category. */
internal data class SetupCategory(val id: String, val name: String, val group: String)

/** A category template with its categories by place, as the draft leaves them out (budget_templates.rs). */
internal data class SetupTemplate(val id: String, val name: String, val places: List<SetupCategory>)

/** The templates `budgetTemplates` gives; one with no categories isn't offered here: Skip setup does that. */
internal fun setupTemplates(rows: List<JSONObject>): List<SetupTemplate> = rows.map { row ->
    SetupTemplate(row.optString("id"), row.optString("name"), row.records("groups").flatMapIndexed { g, group ->
        group.strings("categories").mapIndexed { c, name -> SetupCategory("$g.$c", name, group.optString("name")) }
    })
}.filter { it.places.isNotEmpty() }

private fun JSONObject.strings(key: String): List<String> = optJSONArray(key)?.let { list -> List(list.length()) { list.optString(it) } }.orEmpty()

/** The answers so far for a budget that isn't made yet, kept on the phone as they're typed. */
internal data class SetupDraft(val step: Int = 1, val name: String, val format: SetupFormat, val accounts: List<SetupAccount> = listOf(SetupAccount()),
                               val template: String = "everyday", /** Template categories left out, by place. */ val leftOut: Set<String> = emptySet(),
                               /** Names added; one taken away is blanked, so the others keep the place their amounts are kept under. */ val added: List<String> = emptyList(),
                               val amounts: Map<String, SetupAmount> = emptyMap(), val income: String = "") {
    /** Another set has other categories in the same places: what was left out and typed goes with the old one. */
    fun choose(id: String): SetupDraft = if (id == template) this else copy(template = id, leftOut = emptySet(), amounts = amounts.filterKeys { it.startsWith("+") })

    /** The categories added by name, under [group]. */
    fun own(group: String): List<SetupCategory> = added.mapIndexedNotNull { place, name -> name.trim().takeIf(String::isNotEmpty)?.let { SetupCategory("+$place", it, group) } }
    /** The categories the answers make, in order: the template's that weren't left out, then the added ones. */
    fun categories(from: SetupTemplate?, group: String): List<SetupCategory> = from?.places.orEmpty().filter { it.id !in leftOut } + own(group)

    /**
     * The answers a draft holds when it's left on [at], as the engine takes them (setup::Answers). Typed
     * accounts always count. The categories and what they cost count from the third step on: until
     * someone has been through the second, the set on show is the app's suggestion, not their answer.
     */
    fun answers(at: Int): JSONObject {
        val answers = JSONObject().put("name", name.trim()).put("currency", format.currency).put("numberFormat", format.number()).put("dateFormat", format.date)
            .put("accounts", JSONArray(accounts.filter { it.named }.map { it.answer(format) }))
        if (at < 3) return answers
        answers.put("template", template).put("leftOut", JSONArray(leftOut.sorted())).put("added", JSONArray(added))
            .put("amounts", JSONArray(amountAnswers(amounts, format).filter { it.getLong("amount") > 0 }))
        format.size(income).takeIf { it > 0 }?.let { answers.put("expectedIncome", it) }
        return answers
    }

    fun text(): String = JSONObject().put("step", step).put("name", name).put("currency", format.currency).put("numberFormat", format.number()).put("dateFormat", format.date)
        .put("accounts", JSONArray(accounts.map { JSONObject().put("name", it.name).put("type", it.type).put("balance", it.balance).put("positive", it.positive) }))
        .put("template", template).put("leftOut", JSONArray(leftOut.sorted())).put("added", JSONArray(added))
        .put("amounts", JSONObject().apply { amounts.forEach { (id, amount) -> put(id, JSONObject().put("amount", amount.text).put("yearly", amount.yearly)) } })
        .put("income", income).toString()

    companion object {
        /** A new draft, in the phone's own formats. */
        fun new(name: String) = SetupDraft(name = name, format = SetupFormat.local())

        /** Each category's amount as the engine takes it, a year's as a year's. */
        fun amountAnswers(amounts: Map<String, SetupAmount>, format: SetupFormat): List<JSONObject> = amounts.toSortedMap().map { (id, amount) ->
            JSONObject().put("category", id).put("amount", format.size(amount.text)).put("period", if (amount.yearly) "year" else "month")
        }

        /** A draft as it was kept, or null when there's none to go on with. A field that doesn't read is left as a new draft has it. */
        fun parse(text: String?): SetupDraft? {
            val saved = runCatching { JSONObject(text ?: return null) }.getOrNull() ?: return null
            if (saved.optString("currency").isBlank()) return null
            val new = SetupDraft(name = saved.optString("name"), format = SetupFormat.of(saved))
            return new.copy(step = saved.optInt("step", 1).coerceIn(1, 4),
                accounts = saved.records("accounts").map { row ->
                    SetupAccount(row.optString("name"), row.optString("type").takeIf { it in SetupAccount.TYPES } ?: "checking", row.optString("balance"), row.optBoolean("positive"))
                }.ifEmpty { new.accounts },
                template = saved.optString("template").ifBlank { new.template }, leftOut = saved.strings("leftOut").toSet(), added = saved.strings("added"),
                amounts = saved.optJSONObject("amounts")?.let { rows ->
                    rows.keys().asSequence().mapNotNull { id -> rows.optJSONObject(id)?.let { id to SetupAmount(it.optString("amount"), it.optBoolean("yearly")) } }.toMap()
                }.orEmpty(), income = saved.optString("income"))
        }
    }
}

/** How spending will keep arriving: typed in, from the bank's file, from a bank connection, or read from the bank's texts. */
internal enum class SetupRoute(val key: String) { Type("type"), File("file"), Bank("bank"), Texts("texts") }

/**
 * A budget's setup on this phone: whether its setup card shows, whether its money was given jobs in the
 * walkthrough, how its spending will keep arriving, and whether Budget still has to say it's [ready].
 * Kept on the phone, never in the budget. A budget gets one when the walkthrough makes or opens it, or
 * when it's opened while it isn't in use yet ([SetupStatus.takeIn]).
 */
internal data class SetupMark(val card: Boolean = true, val assigned: Boolean = false, val keep: SetupRoute? = null, val ready: Boolean = false) {
    fun text(): String = JSONObject().put("card", card).put("assigned", assigned).put("ready", ready).apply { keep?.let { put("keep", it.key) } }.toString()

    companion object {
        /** A mark as it was kept, or null for a budget this phone hasn't given one. */
        fun parse(text: String?): SetupMark? {
            val saved = runCatching { JSONObject(text ?: return null) }.getOrNull()?.takeIf { it.has("card") } ?: return null
            return SetupMark(saved.optBoolean("card"), saved.optBoolean("assigned"), SetupRoute.entries.firstOrNull { it.key == saved.optString("keep") }, saved.optBoolean("ready"))
        }
    }
}

/** What a budget still lacks, as the engine reads it (setup/open.rs `status`). */
internal data class SetupStatus(/** The walkthrough's steps it doesn't answer yet, in order, from 1. */ val left: List<Int>,
                                /** Setup can be offered: a sample or an import was set up somewhere else. */ val offered: Boolean = true,
                                /** A budget with no mark is taken into setup. */ val takeIn: Boolean = false) {
    companion object {
        fun parse(reply: JSONObject): SetupStatus = SetupStatus(reply.optJSONArray("left")?.let { list -> List(list.length()) { list.optInt(it) } }.orEmpty(),
            reply.optBoolean("offered"), reply.optBoolean("takeIn"))
        fun params(unassigned: Long, mark: SetupMark?): JSONObject =
            JSONObject().put("unassigned", unassigned).put("assigned", mark?.assigned == true).put("kept", mark?.keep != null)
    }
}

/** What the setup card shows: the finished walkthrough's line, or the steps left. */
internal sealed interface SetupCardKind {
    data class Ready(val route: SetupRoute) : SetupCardKind
    data class Steps(val left: List<Int>) : SetupCardKind
}

/** Which setup card a budget shows, if any: just finished, its line, once; else what's left, until it's hidden. */
internal fun setupCardKind(status: SetupStatus?, mark: SetupMark?): SetupCardKind? = when {
    status == null || mark == null || !status.offered -> null
    mark.ready && mark.keep != null -> SetupCardKind.Ready(mark.keep)
    mark.card && status.left.isNotEmpty() -> SetupCardKind.Steps(status.left)
    else -> null
}

/** What the steps show of an open budget (setup/open.rs `page`). */
internal data class SetupPage(val accounts: List<Account>, val groups: List<Group>, val expectedIncome: Long) {
    data class Account(val id: String, val name: String, val type: String, val card: Boolean, val balance: Long)
    /** [unused]: nothing uses it yet, so it can still be left out. [plain]: it takes a plain amount a month; one with a target of another kind keeps it. */
    data class Category(val id: String, val name: String, val unused: Boolean, val plain: Boolean, val target: Long)
    data class Group(val name: String, val categories: List<Category>)

    val categories get() = groups.flatMap { it.categories }
    /** The categories the third step asks about. */
    val costed get() = groups.flatMap { group -> group.categories.filter { it.plain }.map { SetupCategory(it.id, it.name, group.name) } }

    companion object {
        fun parse(reply: JSONObject): SetupPage = SetupPage(
            reply.records("accounts").map { Account(it.optString("id"), it.optString("name"), it.optString("type"), it.optBoolean("card"), it.optLong("balance")) },
            reply.records("groups").map { group ->
                Group(group.optString("name"), group.records("categories").map {
                    Category(it.optString("id"), it.optString("name"), it.optBoolean("unused"), it.optBoolean("plain"), it.optLong("target"))
                })
            }, reply.optLong("expectedIncome"))
    }
}

/** What giving the money its jobs would do, as the engine works it out (setup/open.rs `Plan`). */
internal data class SetupPlan(/** Unassigned now; what's assigned in all; and what that leaves. */ val have: Long = 0, val total: Long = 0, val left: Long = 0,
                              /** How far the month's own categories fall short of what they cost. Cards come after them. */ val short: Long = 0,
                              /** The cards money is set aside for or owed on: how many, and the name when it's one. */ val cards: Long = 0, val card: String? = null,
                              val toCards: Long = 0, val owed: Long = 0, val cardsShort: Long = 0,
                              /** Where what's left can go, when everything is covered: the budget's Emergency fund. */ val spare: String? = null,
                              val groups: List<Group> = emptyList()) {
    data class Row(val id: String, val name: String, val amount: Long)
    data class Group(val name: String, val amount: Long, val categories: List<Row>)

    /** The leftover that goes to the spare category, when that was asked for and there is one. */
    fun spared(toSpare: Boolean): Long = if (toSpare && spare != null) left else 0

    fun tone(toSpare: Boolean): SetupTone = if (short > 0) SetupTone.Warning else if (total > 0 || spared(toSpare) > 0 || left > 0) SetupTone.Good else SetupTone.Plain

    /** The month's own categories: short, covered, left over, or exactly spent. */
    fun month(toSpare: Boolean, money: (Long) -> String): List<PhrasePart> {
        val sparing = spared(toSpare) > 0
        return when {
            short > 0 -> setupLine(money(short)) { Words[R.string.your_month_costs_amount_more_than_you_have_right, it[0]] }
            cardsShort > 0 -> setupLine { Words[R.string.everything_this_month_is_covered] }
            left > 0 && !sparing -> if (spare != null) setupLine(money(left)) { Words[R.string.amount_is_left_over_put_it_in_category_or_keep, it[0], Money.own(spare)] }
                else setupLine(money(left)) { Words[R.string.amount_is_left_over_it_stays_in_unassigned_for, it[0]] }
            total > 0 || sparing -> setupLine { Words[R.string.all_of_it_has_a_job] }
            else -> setupLine { Words[R.string.there_s_nothing_to_assign_yet_add_your_accounts] }
        }
    }

    /** Then the cards, in a sentence of their own: all set aside, part of it, or none yet. Null with none to say. */
    fun cards(money: (Long) -> String): List<PhrasePart>? {
        val one = card?.let(Money::own)
        return when {
            cardsShort > 0 && toCards > 0 && one != null -> setupLine(money(toCards), money(owed), money(cardsShort)) {
                Words[R.string.set_of_the_owed_you_owe_on_card_is_set_aside_the, it[0], it[1], one, it[2]]
            }
            cardsShort > 0 && toCards > 0 -> setupLine(money(toCards), money(owed), money(cardsShort)) {
                Words[R.string.set_of_the_owed_you_owe_on_your_cards_is_set, it[0], it[1], it[2]]
            }
            cardsShort > 0 && one != null -> setupLine(money(owed)) { Words[R.string.the_owed_you_owe_on_card_waits_for_payday, it[0], one] }
            cardsShort > 0 -> setupLine(money(owed)) { Words[R.string.the_owed_you_owe_on_your_cards_waits_for_payday, it[0]] }
            toCards > 0 -> setupLine(money(toCards)) { Words.countAs(R.plurals.amount_is_set_aside_to_pay_your_cards, cards, it[0]) }
            else -> null
        }
    }

    companion object {
        fun parse(reply: JSONObject): SetupPlan = SetupPlan(reply.optLong("have"), reply.optLong("total"), reply.optLong("left"), reply.optLong("short"),
            reply.optLong("cards"), if (reply.isNull("card")) null else reply.optString("card"), reply.optLong("toCards"), reply.optLong("owed"), reply.optLong("cardsShort"),
            reply.optJSONObject("spare")?.optString("name"), reply.records("groups").map { group ->
                Group(group.optString("name"), group.optLong("amount"), group.records("categories").map { Row(it.optString("id"), it.optString("name"), it.optLong("amount")) })
            })
    }
}

internal enum class SetupTone { Good, Warning, Plain }

/**
 * A sentence with its figures as parts of their own, for the page to draw in bold: written with a
 * stand-in for each, so a figure that reads like another part of the sentence is never the one made bold.
 */
internal fun setupLine(vararg figures: String, sentence: (List<String>) -> String): List<PhrasePart> {
    // Characters no name or amount has.
    val marks = figures.indices.map { (0xE000 + it).toChar() }
    val parts = ArrayList<PhrasePart>()
    val words = StringBuilder()
    fun flush() { if (words.isNotEmpty()) parts += PhrasePart(words.toString(), false); words.clear() }
    for (c in sentence(marks.map { it.toString() })) {
        val figure = marks.indexOf(c)
        if (figure < 0) words.append(c) else { flush(); parts += PhrasePart(figures[figure], true) }
    }
    flush()
    return parts
}

/** The totals kept in view over each step's button, and why a step can't go on. */
internal object SetupNotes {
    /** A card with money owed on it. */
    data class Card(val name: String, val owed: Long)

    /** What the cash accounts hold: the money to plan with. A card is owed, not had. */
    fun cash(page: SetupPage?, rows: List<SetupAccount>, format: SetupFormat): Long =
        page?.accounts.orEmpty().filter { !it.card }.sumOf { it.balance } + rows.filter { !it.card && it.named }.sumOf { format.loose(it.balance) }

    /** The cards that owe something. */
    fun cards(page: SetupPage?, rows: List<SetupAccount>, format: SetupFormat): List<Card> =
        (page?.accounts.orEmpty().filter { it.card && it.balance < 0 }.map { Card(it.name, -it.balance) } +
            rows.filter { it.card && it.named && !it.positive }.map { Card(it.name.trim(), format.size(it.balance)) }).filter { it.owed > 0 }

    /** What the accounts come to. */
    fun accounts(cash: Long, cards: List<Card>, money: (Long) -> String): List<PhrasePart> {
        val owed = cards.sumOf { it.owed }
        return if (owed > 0) setupLine(money(cash), money(owed)) { Words[R.string.you_have_amount_to_plan_with_and_owe_owed_on, it[0], it[1]] }
            else setupLine(money(cash)) { Words[R.string.you_have_amount_to_plan_with, it[0]] }
    }

    /** The month's cost beside what there is, with what cards are owed said from the start: it's paid from the same money. */
    fun cost(cost: Long, cash: Long, cards: List<Card>, money: (Long) -> String): List<PhrasePart> {
        val owed = cards.sumOf { it.owed }
        return when (cards.size) {
            0 -> setupLine(money(cost), money(cash)) { Words[R.string.your_month_costs_cost_you_have_have, it[0], it[1]] }
            1 -> setupLine(money(cost), money(owed), money(cash)) { Words[R.string.your_month_costs_cost_plus_owed_owed_on_card_you, it[0], it[1], Money.own(cards[0].name), it[2]] }
            else -> setupLine(money(cost), money(owed), money(cash)) { Words[R.string.your_month_costs_cost_plus_owed_owed_on_your, it[0], it[1], it[2]] }
        }
    }

    /** Why the typed accounts can't go on, or null when they can. */
    fun accountsProblem(rows: List<SetupAccount>, existing: Int, format: SetupFormat): String? {
        for (row in rows) {
            val balance = try { format.cents(row.balance) } catch (error: IllegalArgumentException) { return error.message }
            if (balance != null && !row.named) return Words[R.string.give_the_account_a_name_or_clear_its_balance]
        }
        return if (existing + rows.count { it.named } > 0) null else Words[R.string.add_one_account_with_a_name_to_go_on]
    }

    /** Why the typed amounts can't go on, or null. */
    fun amountsProblem(texts: List<String>, format: SetupFormat): String? {
        for (text in texts) try { format.cents(text) } catch (error: IllegalArgumentException) { return error.message }
        return null
    }
}
