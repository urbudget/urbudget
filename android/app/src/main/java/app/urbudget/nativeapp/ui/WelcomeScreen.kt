package app.urbudget.nativeapp.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.AutoAwesome
import androidx.compose.material.icons.outlined.CloudSync
import androidx.compose.material.icons.outlined.FileOpen
import androidx.compose.material.icons.outlined.FileUpload
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.SetupDraft
import app.urbudget.nativeapp.SetupFormat
import java.util.Currency

/**
 * The first screen: one button into the setup walkthrough, in the money and date formats this phone
 * suggests, with quiet ways around it: the sample, or a budget you already have. No budget is made until
 * the walkthrough is skipped or assigns the money. [exportFile], when there's data here that couldn't be
 * opened, saves it for recovery.
 */
@Composable
internal fun WelcomeScreen(session: SetupSession, busy: Boolean, start: (SetupDraft) -> Unit, sample: (name: String, currency: String) -> Unit, importFile: () -> Unit,
                           exportFile: (() -> Unit)?, signIn: () -> Unit) {
    // A new budget's name starts in the language in use; after that it's the person's data.
    val defaultName = stringResource(R.string.welcome_default_name)
    val sampleName = stringResource(R.string.welcome_sample_name)
    // Answers from an earlier sitting, offered again; else a new draft's guesses.
    val kept = session.draft
    var chosen by rememberSaveable { mutableStateOf<String?>(null) }
    val draft = kept ?: remember(chosen, defaultName) { SetupDraft.parse(chosen) ?: SetupDraft.new(defaultName) }
    var formatting by rememberSaveable { mutableStateOf(false) }
    // How budgeting works, from the quiet link under the button; its last card starts the walkthrough.
    var lesson by rememberSaveable { mutableStateOf(false) }
    fun begin() { if (!busy) { app.urbudget.nativeapp.NativeServices.reportingSignal("setup"); start(draft) } }
    Box(Modifier.fillMaxSize().background(ur.bg), contentAlignment = Alignment.TopCenter) {
        Column(Modifier.widthIn(max = 600.dp).fillMaxSize().verticalScroll(rememberScrollState()).statusBarsPadding().navigationBarsPadding().padding(horizontal = 24.dp, vertical = 28.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp)) {
            // The app icon's two layers: the mark on the brand purple, as on the home screen. The
            // budget library's link above leaves room enough at the top.
            Box(Modifier.size(64.dp).clip(RoundedCornerShape(18.dp)).background(Color(0xFF6D4AE8)), contentAlignment = Alignment.Center) {
                Image(painterResource(R.drawable.ic_launcher_foreground), contentDescription = null, modifier = Modifier.fillMaxSize())
            }
            Spacer(Modifier.height(8.dp))
            Text(stringResource(R.string.welcome_title), style = MaterialTheme.typography.displaySmall, color = ur.text)
            // The walkthrough teaches the method by doing it, so nothing explains it here.
            Text(stringResource(R.string.five_short_steps_to_a_budget_where_all_your), style = MaterialTheme.typography.bodyLarge, color = ur.text2)
            Column(Modifier.fillMaxWidth().padding(top = 8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                // The one thing this screen is for, so it's the one filled button on it.
                PrimaryButton(stringResource(if (kept != null) R.string.continue_setup else R.string.welcome_create), ::begin, Modifier.fillMaxWidth().testTag("welcome-create"), enabled = !busy)
                FormatGuess(draft.format, Modifier.padding(top = 4.dp)) { formatting = true }
                FirstLessonLink({ lesson = true })
            }
            ListCard {
                ListRow(stringResource(R.string.welcome_sample), subtitle = stringResource(R.string.welcome_sample_detail), icon = Icons.Outlined.AutoAwesome,
                    onClick = { if (!busy) sample(sampleName, draft.format.currency) })
            }
            Text(stringResource(R.string.i_already_have_a_budget), Modifier.padding(start = 4.dp, top = 6.dp).semantics { heading() }, style = MaterialTheme.typography.titleSmall, color = ur.text2)
            ListCard {
                ListRow(stringResource(R.string.welcome_import), subtitle = stringResource(R.string.welcome_import_detail), icon = Icons.Outlined.FileOpen, onClick = { if (!busy) importFile() }, divider = true)
                ListRow(stringResource(R.string.welcome_sign_in), subtitle = stringResource(R.string.cloud_sign_in_intro), icon = Icons.Outlined.CloudSync, onClick = { if (!busy) signIn() })
            }
            if (exportFile == null) ListCard { OptionalReports(LocalPreferences.current, welcome = true) }
            if (exportFile != null) ListCard { ListRow(stringResource(R.string.welcome_export_recovery), icon = Icons.Outlined.FileUpload, onClick = exportFile) }
        }
    }
    if (formatting) NewBudgetForm(draft, stringResource(R.string.settings_budget_formats), stringResource(R.string.common_done), { formatting = false }) { next ->
        if (kept != null) session.keep(next) else chosen = next.text()
        formatting = false
    }
    if (lesson) LessonScreen(LessonEnd.Create, draft.format.currency, draft.format.style, close = { lesson = false }, finish = { lesson = false; begin() })
}

/** What a new budget starts in, guessed from the phone: "US Dollar · 10/15/2026", and the way to change it. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun FormatGuess(format: SetupFormat, modifier: Modifier = Modifier, change: () -> Unit) {
    val currency = remember(format.currency, languageKey()) { runCatching { Currency.getInstance(format.currency).getDisplayName(Money.interfaceLocale) }.getOrDefault(format.currency) }
    val date = dateFormatChoices().firstOrNull { it.first == format.date }?.second.orEmpty()
    FlowRow(modifier, horizontalArrangement = Arrangement.Center, itemVerticalAlignment = Alignment.CenterVertically) {
        Text(Money.joined(listOf(currency, date)), style = MaterialTheme.typography.bodyMedium, color = ur.text2, textAlign = TextAlign.Center)
        TextButton(change, Modifier.testTag("welcome-formats"), contentPadding = PaddingValues(horizontal = 10.dp)) {
            Text(stringResource(R.string.change), color = ur.accent, fontWeight = FontWeight.SemiBold)
        }
    }
}

/** What a new budget is called and how it writes money and dates, before it's made: from the first screen, and leaving the sample. */
@Composable
internal fun NewBudgetForm(draft: SetupDraft, title: String, confirm: String, close: () -> Unit, note: String? = null, done: (SetupDraft) -> Unit) {
    var name by remember { mutableStateOf(draft.name) }
    var format by remember { mutableStateOf(draft.format) }
    FormDialog(title, rememberLeave(changed(name, format), close), confirm, { done(draft.copy(name = name.trim(), format = format)) }, enabled = name.isNotBlank()) {
        Field(name, { name = it.take(200) }, stringResource(R.string.budget_name))
        FormatFields(format, { format = it })
        note?.let { Text(it, color = ur.muted, style = MaterialTheme.typography.bodySmall) }
    }
}
