package app.urbudget.nativeapp.ui

import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * Pages load one way (PageLoading.kt): they don't put up spinners, progress bars or pull-to-refresh of
 * their own, load their content into a state that starts empty, or time their own reveals. A spinner
 * of a page's own shows at once, where the shared ones wait out quick work; an empty start blanks a
 * page that has kept content to show. Calls are found across line breaks. What's left on purpose is
 * listed here, each with why; an entry that no longer matches anything fails the test too.
 */
class PageLoadingGuardTest {
    private val shared = "PageLoading.kt"

    /** A spinner, bar or pull-to-refresh outside the shared pieces, by file and a piece of its line, with why it's there. */
    private val indicators = mapOf(
        "SmsImportScreen.kt: LinearProgressIndicator(progress = { shown }" to
            "Reading bank texts takes minutes: this bar fills as the assistant writes its answer, a measure of how far it has got.",
        "SmsImportScreen.kt: else LinearProgressIndicator(Modifier.fillMaxWidth()" to
            "The same reading's bar while the assistant writes corrections and formats, of no known length: it runs in the place the filling bar takes.",
    )

    /** A load into a state that starts empty, outside the shared pieces, by file and a piece of its line, with why. */
    private val emptyStarts = mapOf(
        "AccountsReports.kt: LaunchedEffect(Unit) {" to
            "The account form offers a loan's imported terms once they're found; nothing waits on them and nothing shows until they are.",
        "BudgetScreen.kt: LaunchedEffect(budget, month, askTip, tipLanguage, tipsSeen, minuteDone, model != null, said) {" to
            "The tip a new budget is at (GuideViews.kt): an optional card that shows once the engine names one. Nothing waits on it, the list keeps its place as it comes (KeepAtTop), and the last one stays while the next is asked for.",
        "BankImportDialog.kt: LaunchedEffect(content, session == null) {" to
            "Opens a reading session for a bank file just chosen, in its own sheet; its line under the header says when that's slow.",
        "BankImportDialog.kt: LaunchedEffect(session, content, budget, languageKey(), AmountPrivacy.hidden) {" to
            "A bank file being read and fixed line by line in its own sheet: each reading answers the last change, scoped to its session.",
        "BankImportDialog.kt: LaunchedEffect(draft.view, session, content, budget, languageKey(), AmountPrivacy.hidden) {" to
            "The same sheet's review of what the file will add, worked out again after each change to it.",
        "CloudScreen.kt: LaunchedEffect(signedIn, unlocked) {" to
            "What sync's key is made from, asked only while sync is locked here, to word the unlock row; offline the row asks again when tapped.",
        "DevicePairing.kt: LaunchedEffect(attempt) {" to
            "A pairing code is made fresh each time the sheet asks for one; it's never kept, and its room is held while it's made (DelayedSpinner).",
        "HoldingsSetup.kt: LaunchedEffect(uri) {" to
            "A positions file chosen just now, read once in its own sheet: there's nothing kept to show of a file not read before.",
        "ReportsScreen.kt: LaunchedEffect(key, forecast, apart) {" to
            "A report's figures: the report page chains its figures, strip, portfolio and forecast, fetches the periods either side ahead, and holds the last figures dimmed and untappable (LocalStale) while new ones come.",
        "ReportsScreen.kt: LaunchedEffect(stripKey, strips, stripKey == key) {" to "The same report page's strip of months.",
        "ReportsScreen.kt: LaunchedEffect(portfolioKey, needsPortfolio) {" to "The same report page's portfolio.",
        "ReportsScreen.kt: LaunchedEffect(one, retry, statementHidden) {" to "The Net worth page's statement for its pinned month, in its own dialog, read again when Hide amounts changes.",
        "ReportsScreen.kt: LaunchedEffect(key, sheeted) {" to "The same report page's balance sheet, the engine's statement for the Balance sheet view.",
        "ReportsScreen.kt: LaunchedEffect(savingsKey, saving) {" to "The same report page's savings and certificates, scoped to the filter and language.",
        "ReportsScreen.kt: LaunchedEffect(viewKey, current != null, held != null, statement != null, saved != null, spendable != null) {" to "The same report page's view, built from its figures.",
        "ReportsScreen.kt: LaunchedEffect(forecastKey, forecastReport) {" to "The same report page's forecast.",
        "ReportsScreen.kt: LaunchedEffect(forecastViewKey, forecastCurrent != null) {" to "The same report page's forecast view.",
        "ReportsScreen.kt: LaunchedEffect(request, hidden) {" to
            "The transactions behind a figure, in a sheet opened for that one figure; its room is held while they're found (DelayedSpinner), found again when Hide amounts changes.",
    )

    /** A hand-timed wait outside the shared pieces, by file and a piece of its line, with why. */
    private val waits = mapOf(
        "AppRating.kt: delay(1500)" to "Let the transaction editor close before requesting the native Play review sheet.",
        "AssistantScreen.kt: delay(1500)" to "A reply's copy button shows a tick for a moment after copying.",
        "CloudScreen.kt: delay(5_000)" to "Account & sync asks for the sync status again every few seconds while it's in view.",
        "CloudScreen.kt: delay(30_00" to "\"Last synced 2 minutes ago\" counts on twice a minute.",
        "CloudScreen.kt: delay(6_000)" to "A device just added is asked about again once it has had a moment to sync.",
        "DevicePairing.kt: delay(minOf(left, 1_000L))" to "A pairing code's countdown.",
        "DevicePairing.kt: delay(PAIR_POLL_MS)" to "Asks whether the other device has used the code yet.",
        "InvestmentsScreen.kt: delay(4000)" to "The daily broker sync waits for the app to settle after it opens.",
        "LoanDetails.kt: delay(350)" to "Focuses the rate field once the sheet has finished rising.",
        "LoanHeader.kt: delay(150)" to "A planned loan payment's preview waits for typing to pause before asking the engine where it goes.",
        "LoanPayoff.kt: delay(150)" to "The plan form, the comparison and the payment-lines and statement sheets wait for typing to pause before asking for a preview.",
        "LoanPlanner.kt: delay(200)" to "The planner's what-if waits for typing to pause before asking for the scenario's schedule.",
        "PlanAhead.kt: delay(RestsAfter)" to "A finger sliding along the planner's bars passes many months: the page shows the one it rests on, rather than building each.",
        "PlannerScreen.kt: delay(150)" to "A target being typed in the planner waits for typing to pause before asking the engine for the plan with it.",
        "SearchViews.kt: delay(120)" to "Search UrBudget waits for typing to pause before asking the engine (Request 57).",
        "SearchViews.kt: delay(SearchBackground.LIMIT_MS + 1)" to "Search behind another app is kept a minute at most, then ends (Request 57).",
        "SearchViews.kt: delay(4000)" to "Search's \"no longer there\" notice folds away after a moment (Request 57).",
        "SearchViews.kt: delay(java.time.Duration.between(now, now.toLocalDate().plusDays(1).atStartOfDay())" to "Search left open across local midnight moves to the new day's figures (Request 57).",
        "SearchViews.kt: delay(BUILD_WAIT_MS)" to "Search asks again while the engine is still building the budget's index; the page says it's loading meanwhile (Request 57).",
        "SmsImportScreen.kt: delay(1000)" to "A reading's elapsed time, counted each second.",
        "Toasts.kt: delay(6_000)" to "A fanned-out stack of toasts folds back once it's been left alone a while.",
        "Toasts.kt: delay(left)" to "A toast goes once its time on screen is up.",
        "TransactionsScreen.kt: delay(150)" to "A search settles for a moment before the register is filtered again.",
        "TransactionsScreen.kt: delay(1600)" to "\"All approved\" stays a moment before the notice folds away.",
        "TransactionsScreen.kt: delay(1800)" to "A receipt search focused stays highlighted a moment (Request 57).",
    )

    private val indicator = Regex("""\b((Circular|Linear)(Wavy)?ProgressIndicator|(Contained)?LoadingIndicator|PullToRefresh(Box|Container)?)\s*\(""")
    private val emptyStart = Regex("""produceState\s*<[^()]{0,160}?\?>\s*\(\s*null""")
    private val wait = Regex("""(?<![\w.])delay\s*\(""")
    private val emptyState = Regex("""var\s+(\w+)\s+by\s+remember[^\n]*?mutableStateOf<[^\n]*?\?>\(\s*null\s*\)""")
    private val loadCall = Regex("""withContext\(Dispatchers\.|NativeServices\.|\.query\(|\.await\(|\.serve\(|\.service\(|\.ask\(""")

    private class Finding(val file: String, val line: Int, val text: String)

    @Test
    fun pagesUseTheSharedLoadingPieces() {
        val folder = File("src/main/java/app/urbudget/nativeapp/ui")
        assertTrue("The UI sources aren't where this test looks: ${folder.absolutePath}", folder.isDirectory)
        val found = mutableListOf<String>()
        val used = mutableSetOf<String>()
        fun allow(finding: Finding, allowed: Map<String, String>, what: String) {
            val entry = allowed.keys.firstOrNull { key -> key.substringBefore(": ") == finding.file && finding.text.contains(key.substringAfter(": ")) }
            if (entry != null) used += entry else found += "${finding.file}:${finding.line} $what: ${finding.text.take(140)}"
        }
        folder.listFiles { f -> f.extension == "kt" && f.name != shared }!!.sortedBy { it.name }.forEach { file ->
            val text = file.readText()
            fun at(index: Int) = Finding(file.name, text.lineNumber(index), text.lineAt(index))
            indicator.findAll(text).forEach { allow(at(it.range.first), indicators, "a spinner, bar or pull-to-refresh of its own (use PageProgress, DelayedSpinner or Placeholder)") }
            emptyStart.findAll(text).forEach { allow(at(it.range.first), emptyStarts, "content loaded into an empty state (use rememberPage or rememberPrepared)") }
            wait.findAll(text).forEach { allow(at(it.range.first), waits, "a wait timed by hand (heldFor and DelayedSpinner wait out quick work)") }
            val states = emptyState.findAll(text).map { it.groupValues[1] }.toSet()
            launchedEffects(text).forEach { (start, body) ->
                val loads = states.any { Regex("""\b$it\s*=(?!=)""").containsMatchIn(body) } && loadCall.containsMatchIn(body)
                if (loads) allow(at(start), emptyStarts, "content loaded into an empty state by a LaunchedEffect (use rememberPage)")
            }
        }
        assertTrue("Pages must load through PageLoading.kt:\n" + found.joinToString("\n"), found.isEmpty())
        val stale = (indicators.keys + emptyStarts.keys + waits.keys) - used
        assertTrue("These exceptions no longer match anything; remove them:\n" + stale.joinToString("\n"), stale.isEmpty())
    }

    /**
     * A heading animated with AnimatedContent draws the old month's name in its first frame, under the
     * new month's figures; so does a figure that rolls across a month change. Headings slide in with
     * SlidingLabel, and a figure's roll is drawn afresh for each month (key(month)), rolling only within one.
     */
    @Test
    fun noHeadingOrFigureAnimatesInFromTheLastMonth() {
        val folder = File("src/main/java/app/urbudget/nativeapp/ui")
        val heading = Regex("""AnimatedContent\(\s*(\w*[Mm]onth\w*|label to at|\w*[Pp]eriod\w*)\b""")
        val figure = Regex("""AnimatedContent\(\s*amount\b""")
        val found = mutableListOf<String>()
        folder.listFiles { f -> f.extension == "kt" }!!.sortedBy { it.name }.forEach { file ->
            file.readLines().forEachIndexed { i, line ->
                if (heading.containsMatchIn(line)) found += "${file.name}:${i + 1} a month's name animated with AnimatedContent (use SlidingLabel)"
                if (figure.containsMatchIn(line) && !line.contains("key(month)")) found += "${file.name}:${i + 1} a figure that can roll across a month change (key it by its month)"
            }
        }
        assertTrue(found.joinToString("\n"), found.isEmpty())
    }

    @Test
    fun theGuardFindsCallsSplitAcrossLinesAndTheNewerIndicators() {
        val split = "Box {\n    CircularProgressIndicator\n        (Modifier)\n}"
        assertTrue(indicator.containsMatchIn(split))
        assertTrue(indicator.containsMatchIn("LoadingIndicator()") && indicator.containsMatchIn("ContainedLoadingIndicator()"))
        assertTrue(indicator.containsMatchIn("LinearWavyProgressIndicator()") && indicator.containsMatchIn("PullToRefreshBox(refreshing, {}) {}"))
        assertTrue(emptyStart.containsMatchIn("produceState<List<Pair<String, Int>>?>(\n    null, key) {}"))
        val body = launchedEffects("var rows by remember { mutableStateOf<List<String>?>(null) }\nLaunchedEffect(key) {\n  rows = withContext(Dispatchers.Default) { read() }\n}").single().second
        assertTrue(Regex("""\brows\s*=(?!=)""").containsMatchIn(body) && loadCall.containsMatchIn(body))
    }

    @Test
    fun everyExceptionSaysWhy() {
        (indicators + emptyStarts + waits).forEach { (entry, why) ->
            assertTrue("$entry needs a reason", why.isNotBlank() && entry.contains(".kt: "))
        }
    }

    private fun String.lineNumber(index: Int) = take(index).count { it == '\n' } + 1
    private fun String.lineAt(index: Int) = substring(lastIndexOf('\n', index - 1) + 1, indexOf('\n', index).let { if (it < 0) length else it }).trim()

    /** Each LaunchedEffect's start, and its block. */
    private fun launchedEffects(text: String): List<Pair<Int, String>> = Regex("""LaunchedEffect\s*\(""").findAll(text).mapNotNull { match ->
        val open = text.indexOf('{', match.range.last)
        if (open < 0) return@mapNotNull null
        var depth = 0
        var end = open
        while (end < text.length) {
            if (text[end] == '{') depth++ else if (text[end] == '}' && --depth == 0) break
            end++
        }
        match.range.first to text.substring(open, minOf(end + 1, text.length))
    }.toList()
}
