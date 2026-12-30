package app.urbudget.nativeapp

import androidx.compose.runtime.Immutable
import app.urbudget.nativeapp.ui.Stat
import app.urbudget.nativeapp.ui.axisUnit
import app.urbudget.nativeapp.ui.rows
import app.urbudget.nativeapp.ui.text
import org.json.JSONObject
import java.time.LocalDate
import java.time.YearMonth
import java.time.temporal.ChronoUnit

/*
 * Savings accounts and certificates of deposit, as their card, page and forms show them. The facts
 * are the engine's (urbudget-core `deposits/` and `savings/`): cents, ISO dates, basis points and
 * millionths. Here they're put into words, away from composition.
 */

internal fun JSONObject.isSavingsAccount() = text("kind") == "cash" && optBoolean("onBudget", true) &&
    text("accountType").ifEmpty { optJSONObject("source")?.text("type").orEmpty() } == "savings"

internal fun JSONObject.isCertificateAccount() = text("accountType") == "termDeposit"

/** An account with a page of its own for what it earns (ui/DepositPages.kt). */
internal fun JSONObject.keepsDeposits() = isCertificateAccount() || isSavingsAccount()

/** A step on a certificate or a savings account: what its form is asked for. */
internal data class DepositAsk(
    val command: String, val mode: String,
    /** The certificate, category or dated entry it's about. */
    val id: String = "", val category: String = "",
    /** The bank entry it settles. */
    val match: String = "",
) {
    val form get() = command + "Form"

    fun params(account: String, today: String): JSONObject = JSONObject().put("mode", mode).put("accountId", account).put("today", today).apply {
        if (id.isNotEmpty()) put("id", id)
        if (category.isNotEmpty()) put("categoryId", category)
        if (match.isNotEmpty()) put("match", match)
    }

    companion object {
        const val CERTIFICATE = "termDeposit"
        const val SAVINGS = "savings"
        fun certificate(mode: String, id: String = "", category: String = "", match: String = "") = DepositAsk(CERTIFICATE, mode, id, category, match)
        fun savings(mode: String, id: String = "") = DepositAsk(SAVINGS, mode, id)
    }
}

@Immutable internal data class DepositAnswer(val label: String, val ask: DepositAsk)

/** Something on a certificate account that needs an answer, with the steps that answer it. */
@Immutable internal data class DepositIssue(val key: String, val text: String, val answers: List<DepositAnswer>,
                                            /** The same on the certificate's own card, which already says which one it is; null for what isn't about a certificate. */
                                            val brief: String? = null)

/** A line of a card: what it is and its detail, its amount, and the entry its menu acts on. */
@Immutable internal data class DepositLine(val key: String, val title: String, val detail: String? = null, val value: String? = null, val tone: Tone = Tone.None,
                                           val quiet: Boolean = false, val total: Boolean = false)

@Immutable internal data class DepositLink(val category: String, val name: String, val amount: String)

/**
 * An open certificate in a list: what it's called and holds, how far through its term it is and when
 * that ends. The [account]'s card and the report draw the same one.
 */
@Immutable
internal data class CertificateLine(val id: String, val account: String, val name: String, val amount: String,
                                    /** "First National · 4.50% · Expected profit 451.23", where the list is of several banks'. */ val detail: String?,
                                    /** "4.50% · Matures 3 Feb 2027", and "40 days left". */ val ends: String, val standing: String,
                                    val due: Boolean, /** Its last day is this week. */ val soon: Boolean, val progress: Float)

/** One open certificate, as its card shows it. */
@Immutable
internal data class CertificateCard(
    val id: String, val name: String, val amount: String, val rate: String?, val progress: Float, val start: String, val maturity: String,
    /** "3 days left", "Payment due"; [attention] while that wants looking at, [due] once the day has come. */
    val standing: String, val attention: Boolean, val due: Boolean,
    /** What it needs an answer to; else what happens to it at the end, and what it should pay. */
    val issue: DepositIssue?, val outcome: Stat, val profit: Stat,
    /** How its menu renews it: as it's planned to be, else with its profit. */
    val renew: String,
    /** It pays along the way, and nothing is waiting to be recorded. */
    val pays: Boolean,
    /** The categories its money backs, on an account in the budget; what's still free to link. */
    val links: List<DepositLink>, val free: String?,
    /** The same in a list. */
    val line: CertificateLine,
)

@Immutable
internal data class CertificatesView(
    val locked: String, val lockedNote: String, /** The next maturity and what's expected, of more than one: a lone certificate's card says both. */ val stats: List<Stat>,
    val issues: List<DepositIssue>, val certificates: List<CertificateCard>, /** Only while something is paid before a last day, which each card says. */ val upcoming: List<DepositLine>,
    val year: List<DepositLine>, val past: List<DepositLine>,
    val onBudget: Boolean, val canCombine: Boolean, val hasLoose: Boolean, val archived: Boolean,
)

/** A category being saved for: what it has, how close that is to its target. */
@Immutable
internal data class SavingsGoal(val category: String, val name: String, val account: String, val available: String, val status: String?, val progress: Float?, val reached: Boolean)

@Immutable
internal data class SavingsPageView(
    /** What it earns now and when that's next paid; none until the account has a rate. */
    val now: List<Stat>, val stats: List<Stat>, val goals: List<SavingsGoal>, val months: ColumnModel?,
    val history: List<DepositLine>, val rates: List<DepositLine>, val archived: Boolean,
)

internal object Deposits {
    /** The twelve months through this one, as an account's card and page read them. */
    fun accountRequest(account: String, today: String): JSONObject = YearMonth.parse(today.take(7)).let {
        JSONObject().put("accountId", account).put("today", today).put("from", it.minusMonths(11).toString()).put("to", it.toString())
    }

    fun report(account: JSONObject) = if (account.isSavingsAccount()) "savingsReport" else "termDepositReport"

    // ---------- Words ----------

    /** A certificate's rate, or null where it was given none: only the profit to expect. */
    fun certificateRate(row: JSONObject): String? = row.optLong("ratePpm").takeIf { it > 0 }?.let(::savingsRate)
    /** 42000 is "4.20%", 41375 is "4.1375%". */
    fun savingsRate(ppm: Long) = rate(ppm / 10_000.0, 4)
    fun yieldRate(row: JSONObject): String? = if (row.isNull("yieldPercent")) null else rate(row.optDouble("yieldPercent"), 2)

    /** Two decimals, and up to [most] where the rate has them, with the budget's decimal mark. */
    private fun rate(value: Double, most: Int): String {
        var text = fixed(value, most)
        while (text.endsWith("0") && text.length - text.indexOf('.') > 3) text = text.dropLast(1)
        return Money.ltr(text.replace(".", Money.decimalMark()) + "%")
    }

    /** How far a day ahead is: "3 days left", "Today". */
    fun days(days: Long): String = if (days > 0) Words.count(R.plurals.widget_days_left, days) else Words[R.string.report_today]

    /** Where a certificate stands: matured, a payment that's due, or how far its last day is. */
    fun standing(certificate: JSONObject): String {
        val next = certificate.optJSONObject("next")
        return if (next?.optBoolean("due") == true) Words[if (next.optBoolean("maturity")) R.string.deposit_matured else R.string.deposit_payment_due]
            else days(certificate.optLong("daysLeft"))
    }

    /** What happens to a certificate when it matures, and where its money goes then. */
    fun outcome(certificate: JSONObject, name: (String) -> String): Stat {
        val into = if (certificate.text("plan") == "redeem") name(certificate.text("destination")) else ""
        return Stat(Words[R.string.deposit_when_it_matures], Words[when (certificate.text("plan")) {
            "redeem" -> R.string.deposit_cash_out
            "renewPrincipal", "renewAll" -> R.string.deposit_renew
            else -> R.string.deposit_decide_then
        }], when (certificate.text("plan")) {
            "redeem" -> if (into.isEmpty()) null else Words[R.string.deposit_into_account, Money.own(into)]
            "renewPrincipal" -> Words[R.string.deposit_profit_paid_out]
            "renewAll" -> Words[R.string.deposit_with_the_profit]
            else -> null
        })
    }

    /** How often interest is paid, by the months between payments. */
    fun frequency(months: Int): String = Words[when (months) {
        3 -> R.string.repeat_every_3_months
        6 -> R.string.repeat_twice_a_year
        12 -> R.string.repeat_yearly
        else -> R.string.repeat_monthly
    }]

    /** The words on a button that records a step. */
    fun action(mode: String): String = Words[when (mode) {
        "redeem" -> R.string.deposit_cash_out
        "payout" -> R.string.deposit_record_profit
        "open" -> R.string.deposit_open_certificate
        else -> R.string.deposit_renew
    }]

    /** What was recorded ("Certificate 0007 · Renewed"), said with Undo once it's saved; a change to settings says nothing. */
    fun done(ask: DepositAsk, name: String): String? {
        if (ask.command == DepositAsk.SAVINGS) return if (ask.mode == "credit") Words[R.string.deposit_interest_received] else null
        val step = when (ask.mode) {
            "open", "existing" -> R.string.deposit_opened
            "payout" -> R.string.deposit_profit_paid
            "partial" -> R.string.deposit_partial_withdrawal
            "redeem" -> R.string.deposit_cashed_out
            "renewPrincipal", "renewAll" -> R.string.deposit_renewed
            "batch" -> return Words[R.string.deposit_combined_credit]
            else -> return null
        }
        return Money.joined(listOf(name, Words[step]).filter(String::isNotEmpty))
    }

    // ---------- Certificates ----------

    fun active(report: JSONObject): List<JSONObject> = report.rows("certificates").filter { it.isNull("closed") }

    /** Principal not linked to a category yet, on a certificate that backs the budget. */
    fun unlinked(certificate: JSONObject): Long = certificate.optLong("outstanding") - certificate.rows("links").sumOf { it.optLong("amount") }

    /**
     * What needs an answer: a payment whose day has come, a bank entry that looks like a
     * certificate's, and money in the account that isn't in one. A due certificate whose bank entry
     * is already in is asked about once, by the entry.
     */
    fun issues(report: JSONObject, currency: String): List<DepositIssue> = buildList {
        val matches = report.rows("matches")
        val answered = matches.flatMap { match -> match.rows("actions").map { it.text("id") } }.toSet()
        active(report).filter { it.optJSONObject("next")?.optBoolean("due") == true && it.text("id") !in answered }.forEach { certificate ->
            val next = certificate.getJSONObject("next")
            val name = Money.own(certificate.text("name"))
            val (text, brief) = if (next.optBoolean("maturity"))
                Words[R.string.deposit_reference_matured_on_date_record_what_the, name, Money.date(certificate.text("maturity")), Money.format(certificate.optLong("outstanding"), currency)] to
                    Words[R.string.deposit_what_did_the_bank_do_with_the_money]
            else {
                val amount = Money.format(next.optLong("profit"), currency); val day = Money.date(next.text("date"))
                Words[R.string.deposit_reference_was_due_to_pay_about_amount_on, name, amount, day] to Words[R.string.deposit_about_amount_was_due_on_date, amount, day]
            }
            val modes = next.optJSONArray("actions")?.let { a -> (0 until a.length()).map(a::optString) }.orEmpty()
            add(DepositIssue(certificate.text("id"), text, modes.map { DepositAnswer(action(it), DepositAsk.certificate(it, certificate.text("id"))) }, brief))
        }
        matches.forEach { match ->
            val actions = match.rows("actions")
            val id = match.text("transactionId")
            val day = Money.date(match.text("date"))
            val text = if (actions.firstOrNull()?.text("id").isNullOrEmpty()) Words[R.string.deposit_amount_moved_here_on_date_isnt_in_a, Money.format(-match.optLong("amount"), currency), day]
                else Words[R.string.deposit_amount_from_payee_came_in_on_date, Money.format(match.optLong("amount"), currency), Money.own(match.text("payee")), day]
            add(DepositIssue(id, text, actions.map {
                DepositAnswer(listOf(action(it.text("mode")), Money.own(it.text("reference"))).filter(String::isNotEmpty).joinToString(" "),
                    DepositAsk.certificate(it.text("mode"), it.text("id"), match = id))
            }))
        }
        val difference = report.optJSONObject("totals")?.optLong("difference") ?: 0L
        val archived = report.rows("allocation").firstOrNull()?.optBoolean("archived") == true
        if (difference > 0) add(DepositIssue("difference", Words[R.string.deposit_amount_in_this_account_isnt_in_a, Money.format(difference, currency)],
            if (archived) emptyList() else listOf(DepositAnswer(Words[R.string.deposit_use_existing_balance], DepositAsk.certificate("existing")))))
        else if (difference < 0) add(DepositIssue("difference", Words[R.string.deposit_the_certificates_come_to_amount_more_than, Money.format(-difference, currency)], emptyList()))
    }

    fun certificates(report: JSONObject, currency: String, name: (String) -> String): CertificatesView {
        fun money(amount: Long) = Money.format(amount, currency)
        val totals = report.optJSONObject("totals") ?: JSONObject()
        val held = report.rows("allocation").firstOrNull() ?: JSONObject()
        val onBudget = held.optBoolean("onBudget")
        val active = active(report)
        val soonest = active.filter { it.optLong("daysLeft") >= 0 }.minByOrNull { it.text("maturity") }
        val free = if (onBudget) active.sumOf(::unlinked) else 0L
        val place = Words[if (onBudget) R.string.deposit_on_budget else R.string.deposit_off_budget]
        val next = Stat(Words[R.string.deposit_next_maturity], soonest?.let { Money.date(it.text("maturity")) } ?: "—", soonest?.let { days(it.optLong("daysLeft")) })
        val known = active.filterNot { it.isNull("estimatedProfit") }
        val expected = Stat(Words[R.string.deposit_expected_profit], if (known.isEmpty()) "—" else money(known.sumOf { it.optLong("estimatedProfit") }))
        val gain = totals.optLong("gain")
        val issues = issues(report, currency)
        return CertificatesView(
            locked = money(totals.optLong("principal")),
            lockedNote = if (free > 0 && active.size > 1) Money.joined(listOf(place, Words[R.string.deposit_amount_not_linked, money(free)])) else place,
            stats = if (active.size > 1) listOf(next, expected) else emptyList(),
            issues = issues, certificates = active.map { row -> certificate(row, currency, issues.firstOrNull { it.key == row.text("id") && it.brief != null }, name) },
            upcoming = report.rows("upcoming").filterNot { it.optBoolean("due") }.let { ahead -> if (ahead.all { it.optBoolean("maturity") }) emptyList() else ahead }
                .mapIndexed { i, row -> upcoming(row, i, currency) },
            year = listOf(R.string.deposit_new_certificates to totals.optLong("placed"), R.string.deposit_principal_returned to totals.optLong("returned"),
                R.string.deposit_profit_paid_out to totals.optLong("distributed"), R.string.deposit_profit_kept_in to totals.optLong("retained"),
                R.string.loan_fee_fees to -totals.optLong("fees")).filter { it.second != 0L }.map { (label, amount) -> DepositLine("year:$label", Words[label], value = money(amount)) }
                .let { flows -> if (flows.isEmpty() && gain == 0L) flows else flows + DepositLine("year:net", Words[R.string.deposit_net_earnings], value = Money.signed(gain, currency), tone = tone(gain), total = true) },
            past = report.rows("certificates").filterNot { it.isNull("closed") }.sortedByDescending { it.text("closed") }.map { row ->
                val profit = row.optLong("earned")
                DepositLine(row.text("id"), row.text("name"), Money.joined(listOf(money(row.optLong("principal")), "${Money.date(row.text("start"))} – ${Money.date(row.text("closed"))}")),
                    Money.signed(profit, currency), tone(profit))
            },
            onBudget = onBudget, canCombine = active.size > 1,
            hasLoose = totals.optLong("difference") > 0, archived = held.optBoolean("archived"))
    }

    /** A certificate as its account lists it: its rate stands beside its last day. */
    private fun line(row: JSONObject, currency: String) = line(row, currency, null,
        Money.joined(listOfNotNull(certificateRate(row), ends(row))))

    fun line(row: JSONObject, currency: String, detail: String?, ends: String): CertificateLine {
        val next = row.optJSONObject("next")
        return CertificateLine(row.text("id"), row.text("accountId"), row.text("name"), Money.format(row.optLong("outstanding"), currency), detail, ends, standing(row),
            due = next?.optBoolean("due") == true, soon = next?.optBoolean("soon") == true && next.optBoolean("maturity"), progress = (row.optInt("progress") / 100f).coerceIn(0f, 1f))
    }

    /** "Matures 3 Feb 2027"; the day alone once it has come, which its standing says. */
    fun ends(row: JSONObject): String {
        val day = Money.date(row.text("maturity")); val next = row.optJSONObject("next")
        return if (next?.optBoolean("due") == true && next.optBoolean("maturity")) day else "${Words[R.string.deposit_matures]} $day"
    }

    private fun certificate(row: JSONObject, currency: String, issue: DepositIssue?, name: (String) -> String): CertificateCard {
        fun money(amount: Long) = Money.format(amount, currency)
        val next = row.optJSONObject("next")
        val line = line(row, currency)
        val free = unlinked(row)
        return CertificateCard(
            id = line.id, name = line.name, amount = line.amount,
            rate = certificateRate(row), progress = line.progress,
            start = Money.date(row.text("start")), maturity = Money.date(row.text("maturity")),
            standing = line.standing, attention = line.due || line.soon, due = line.due,
            issue = issue, outcome = outcome(row, name),
            // Over its term, and next where that's sooner.
            profit = Stat(Words[R.string.deposit_expected_profit], if (row.isNull("estimatedProfit")) "—" else money(row.optLong("estimatedProfit")),
                if (next == null || line.due || next.optBoolean("maturity")) null
                else Words[R.string.deposit_next_payment_date_about_amount, Money.date(next.text("date")), money(next.optLong("profit"))]),
            renew = if (row.text("plan") == "renewPrincipal") "renewPrincipal" else "renewAll", pays = row.optInt("interval") > 0 && !line.due,
            links = if (row.optBoolean("onBudget")) row.rows("links").map { DepositLink(it.text("id"), it.text("name"), money(it.optLong("amount"))) } else emptyList(),
            free = if (row.optBoolean("onBudget") && free > 0) Words[R.string.deposit_amount_not_linked, money(free)] else null, line = line)
    }

    /** A payment ahead: its day, whose it is and what it is, and the money it brings. */
    private fun upcoming(row: JSONObject, index: Int, currency: String): DepositLine {
        val cash = row.optLong("cash")
        val maturing = row.optBoolean("maturity")
        val what = Words[when {
            !maturing -> R.string.deposit_profit
            row.text("plan") == "review" -> R.string.deposit_decide_at_maturity
            row.optLong("renewing") != 0L -> R.string.deposit_renews
            else -> R.string.deposit_matures
        }]
        return DepositLine("$index:${row.text("id")}:${row.text("date")}", Money.date(row.text("date")), Money.joined(listOf(row.text("name"), what)),
            Money.format(if (maturing && cash == 0L) row.optLong("principal") else cash, currency), if (cash != 0L) Tone.Positive else Tone.None, quiet = cash == 0L)
    }

    // ---------- Savings ----------

    fun savings(report: JSONObject, currency: String, name: (String) -> String): SavingsPageView {
        fun money(amount: Long) = Money.format(amount, currency)
        val account = report.rows("accounts").firstOrNull() ?: JSONObject()
        val accountId = account.text("accountId")
        val current = account.optJSONObject("current")
        val terms = account.rows("terms")
        val next = report.rows("estimates").firstOrNull()
        // Only interest paid to another account says where it goes.
        val into = current?.text("destination")?.takeIf { it != accountId }?.let(name).orEmpty()
        return SavingsPageView(
            now = if (terms.isEmpty()) emptyList() else listOf(
                Stat(Words[R.string.deposit_rate], current?.let { savingsRate(it.optLong("ratePpm")) } ?: "—", current?.let { c ->
                    Money.joined(listOf(frequency(c.optInt("frequency")), if (into.isEmpty()) "" else Words[R.string.deposit_into_account, Money.own(into)]).filter(String::isNotEmpty)) }),
                Stat(Words[R.string.deposit_next_interest], next?.let { money(it.optLong("amount")) } ?: "—", next?.let { Money.date(it.text("date")) })),
            stats = listOf(
                Stat(Words[R.string.deposit_earned_in_12_months], money(account.optLong("earned")), yieldRate(account)?.let { Words[R.string.deposit_rate_yield, it] }),
                Stat(Words[R.string.next_12_months], money(report.optJSONObject("combined")?.optLong("projectedInterest") ?: 0L),
                    Words[if (report.optBoolean("incomplete")) R.string.deposit_forecast_incomplete else R.string.deposit_estimate])),
            goals = report.rows("goals").map { goal(it, currency) },
            months = if (account.optLong("earned") > 0) report.rows("months").let { months ->
                columnModel(Words[R.string.deposit_interest_by_month], months.map { it.text("month") },
                    listOf(ColumnSeries("interest", Words[R.string.deposit_interest], 0, months.map { it.optLong("interest").toDouble() })),
                    { money(Math.round(it)) }, { compactMoney(it) }, axisUnit(currency))
            } else null,
            history = account.rows("history").mapIndexed { i, credit ->
                val into = credit.text("destination").takeIf { it.isNotEmpty() && it != accountId }?.let(name).orEmpty()
                DepositLine(credit.text("id").ifEmpty { "$i" }, Money.date(credit.text("date")), if (into.isEmpty()) null else Words[R.string.deposit_into_account, Money.own(into)],
                    Money.signed(credit.optLong("amount"), currency), Tone.Positive)
            },
            rates = terms.asReversed().map { DepositLine(it.text("id"), savingsRate(it.optLong("ratePpm")), Words[R.string.deposit_from_date, Money.date(it.text("id"))]) },
            archived = account.optBoolean("archived"))
    }

    fun goal(row: JSONObject, currency: String): SavingsGoal {
        val target = if (row.isNull("target")) null else row.optLong("target")
        val left = row.optLong("remaining")
        return SavingsGoal(row.text("categoryId"), row.text("category"), row.text("account"), Money.format(row.optLong("available"), currency),
            target?.let { if (left == 0L) Words[R.string.deposit_reached_target, Money.format(it, currency)] else Words[R.string.deposit_amount_to_go_of_target, Money.format(left, currency), Money.format(it, currency)] },
            target?.let { (row.optInt("progress") / 100f).coerceIn(0f, 1f) }, target != null && left == 0L)
    }

    private fun tone(amount: Long) = if (amount > 0) Tone.Positive else if (amount < 0) Tone.Negative else Tone.None
}

/**
 * A form as the engine asks it (deposits/views.rs, savings/views.rs) and what's been typed into it.
 * Each change makes a new draft, so the sheet draws one and saving sends one.
 */
@Immutable
internal class DepositDraft private constructor(val ask: DepositAsk, val form: JSONObject, val values: Map<String, String>) {
    constructor(ask: DepositAsk, form: JSONObject) : this(ask, form, start(form))

    val fields: List<JSONObject> = form.rows("fields")
    val renewing = ask.mode == "renewAll" || ask.mode == "renewPrincipal"
    /** What the certificate it's about is called ("Certificate 0007"); its title has the bare reference ("Renew 0007"). */
    val name = form.optJSONObject("term")?.text("name").orEmpty()
    val title = listOf(if (renewing) Words[R.string.deposit_renew] else form.text("title"), Money.own(form.optJSONObject("term")?.text("reference").orEmpty())).filter(String::isNotEmpty).joinToString(" ")

    /** The bank entry it settles, asked first where there's one to choose; the rest; each certificate of one credit; and what few need. */
    val entries = fields.filter { it.text("role") == "entry" && !it.optBoolean("more") }
    val certificates = fields.filter { it.optJSONObject("term") != null }
    val main = fields.filter { !it.optBoolean("more") && it.optJSONObject("term") == null && it.text("role") != "entry" }
    val extra = fields.filter { it.optBoolean("more") }

    /** Whether the options few need start open: the engine says so when one of them holds more than its default, so nothing is saved out of sight. */
    val startsOpen get() = form.optBoolean("expanded")

    fun value(name: String) = values[name].orEmpty()
    fun option(field: JSONObject): JSONObject? = field.rows("options").firstOrNull { it.text("id") == value(field.text("name")) }

    /** Takes a value, and with a choice what comes with it (a bank entry's date, account and amount). */
    fun with(name: String, value: String): DepositDraft {
        val next = values.toMutableMap()
        // Interest usually covers everything up to the day it was paid.
        if (name == "date" && next["through"] != null && next["through"] == next["date"]) next["through"] = value
        next[name] = value
        fields.firstOrNull { it.text("name") == name }?.rows("options")?.firstOrNull { it.text("id") == value }?.optJSONObject("defaults")?.let { given ->
            given.keys().forEach { key -> next[key] = shown(fields.firstOrNull { it.text("name") == key }, given.text(key)) }
        }
        return DepositDraft(ask, form, next)
    }

    /** The renewal's other way (profit kept in, or paid out): its own fields, with what's typed carried across. */
    fun renewed(mode: String, other: JSONObject): DepositDraft {
        val start = start(other)
        return DepositDraft(ask.copy(mode = mode), other, start + values.filterKeys { it in start })
    }

    /** What it comes to with the figures typed so far (the form's `total`): what's paid out, or the size of the new certificate. */
    fun total(currency: String): Pair<String, String>? = form.optJSONObject("total")?.let { total ->
        // A figure still being typed counts for nothing.
        fun typed(list: String): Long = total.optJSONArray(list)?.let { a -> (0 until a.length()).sumOf { i -> runCatching { Money.parse(value(a.optString(i))) }.getOrDefault(0L) } } ?: 0L
        total.text("label") to Money.format(total.optLong("base") + typed("add") - typed("less"), currency)
    }

    /** What's saved: the form's own parameters with the values, amounts as the engine reads them. */
    fun args(): JSONObject = JSONObject((form.optJSONObject("params") ?: JSONObject()).toString()).apply {
        values.forEach { (name, value) ->
            val money = fields.firstOrNull { it.text("name") == name }?.text("kind") == "money" && value.isNotBlank()
            put(name, if (money) plain(value) else value)
        }
    }

    private companion object {
        fun start(form: JSONObject) = form.rows("fields").associate { it.text("name") to shown(it, it.text("value")) }

        /** An amount or a rate as the budget writes it; the engine's are plain decimals ("1234.56"). */
        fun shown(field: JSONObject?, value: String) = when (field?.text("kind")) {
            "money" -> (if (Money.usesWholeUnits(Money.currency)) value.removeSuffix(".00") else value).replace(".", Money.decimalMark())
            "percent" -> value.replace(".", Money.decimalMark())
            else -> value
        }

        /** Back to a plain decimal. What can't be read as an amount goes as it was typed, for the engine to say so. */
        fun plain(value: String) = runCatching { java.math.BigDecimal.valueOf(Money.parse(value), 2).toPlainString() }.getOrDefault(value)
    }
}

/** A category whose money is partly in certificates: what it can spend now, over what it has and how much of that is locked. */
@Immutable
internal data class LockedCategory(val row: FigureRow, /** "120.00 short of what's locked", when the category has less than it has locked. */ val gap: String?)

/** Savings & Deposits' second view, also opened from the budget. */
const val LIQUIDITY_VIEW = "liquidity"

/** Whether certificates back the budget, so part of its money is locked. */
internal fun JSONObject.backsBudget() = rows("accounts").any { it.isCertificateAccount() && AccountTypes.onBudget(it) }

/** What the budget's cash looks like while certificates hold some of it (the engine's `liquidityReport`), as its row and its page draw it. */
@Immutable
internal data class LiquidityView(
    val locked: String,
    /** Said only when what's scheduled can't be paid, or can't with usual spending added. */
    val warning: String?, val tiles: List<Tile>, val title: String, val chart: LinesModel?, val legend: List<LegendItem>,
    val categories: List<LockedCategory>,
    /** Why the forecast doesn't cover everything. */
    val incomplete: String?,
) : ReportView { override val id get() = LIQUIDITY_VIEW }

internal object Liquidity {
    fun view(report: JSONObject, currency: String): LiquidityView {
        fun money(amount: Long) = Money.format(amount, currency)
        val today = report.text("today")
        val loose = report.optLong("unlinked")
        val matures = report.text("nextMaturity")
        val locked = money(report.optLong("locked"))
        val title = Words[R.string.deposit_cash_through_date, Money.date(report.text("through"))]
        // A balance a day from today, drawn as the forecast draws its own.
        fun line(key: String) = report.optJSONArray(key)?.let { days -> List(days.length()) { days.optLong(it).toDouble() } }.orEmpty()
        val values = line("line")
        val days = LocalDate.parse(today).let { start -> List(values.size) { start.plusDays(it.toLong()).toString() } }
        val lines = listOf(LineSeries("forecast", Words[R.string.report_forecast], 0, values), LineSeries("known", Words[R.string.report_known_only], 1, line("known"), dashed = true))
        return LiquidityView(
            locked = locked,
            warning = report.optJSONObject("gap")?.let { Words[R.string.deposit_cash_could_run_amount_short_from_date, money(it.optLong("amount")), Money.date(it.text("date"))] },
            tiles = listOfNotNull(
                Tile(Words[R.string.deposit_accessible_cash], money(report.optLong("liquid")), Words[R.string.deposit_checking_savings_and_cash_accounts]),
                Tile(Words[R.string.deposit_locked_in_certificates], locked, if (loose != 0L) Words[R.string.deposit_amount_not_linked, money(loose)] else null),
                report.optJSONObject("lowest")?.let {
                    Tile(Words[R.string.report_lowest_point], money(it.optLong("amount")), if (it.text("date") == today) Words[R.string.report_today_lower] else Money.date(it.text("date")),
                        if (it.optLong("amount") < 0) Tone.Negative else Tone.None)
                },
                if (matures.isEmpty()) null else Tile(Words[R.string.deposit_next_maturity], Money.date(matures), Money.joined(listOf(Money.own(report.text("nextName")),
                    Deposits.days(ChronoUnit.DAYS.between(LocalDate.parse(today), LocalDate.parse(matures)))).filter { it.isNotEmpty() }))),
            title = title,
            chart = if (days.isEmpty()) null else linesModel(title, days, lines, { money(Math.round(it)) }, { compactMoney(it) }, axisUnit(currency),
                xTick = { day, i -> if (i == 0) plainTick(Words[R.string.report_today]) else if (day.endsWith("-01")) plainTick(monthAbbrev(day)) else null }, title = Money::date),
            legend = lines.map { LegendItem(it.label, it.color, line = true, dashed = it.dashed) },
            categories = report.rows("categories").map { row ->
                val gap = row.optLong("fundingGap")
                LockedCategory(FigureRow(row.text("categoryId"), row.text("name"), money(row.optLong("accessible")),
                    Money.joined(listOf("${Words[R.string.budget_available]} ${money(row.optLong("available"))}", Words[R.string.deposit_amount_locked, money(row.optLong("locked"))]))),
                    if (gap > 0) Words[R.string.deposit_amount_short_of_whats_locked, money(gap)] else null)
            },
            incomplete = if (report.optBoolean("incomplete")) report.text("forecastError").ifEmpty { Words[R.string.deposit_forecast_incomplete] } else null)
    }
}
