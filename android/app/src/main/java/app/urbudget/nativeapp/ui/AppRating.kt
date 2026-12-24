package app.urbudget.nativeapp.ui

import android.content.Context
import androidx.activity.compose.LocalActivity
import androidx.compose.runtime.*
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.isPracticeBudget
import app.urbudget.nativeapp.isSampleBudget
import com.google.android.play.core.review.ReviewManagerFactory
import kotlinx.coroutines.delay
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlin.coroutines.resume

/** Only a successful manual entry signals the host. Imports, sync and edits bypass it. */
internal val LocalRating = staticCompositionLocalOf<() -> Unit> { {} }

/** The transaction is already saved. Review availability must never affect that result. */
internal suspend fun requestRating(
    ready: () -> Boolean,
    prepare: suspend () -> (() -> Unit)?,
    markRequested: () -> Unit,
) {
    if (!ready()) return
    val launch = prepare() ?: return
    if (!ready()) return
    launch()
    markRequested()
}

/** Keep the request above the editor so closing its sheet doesn't cancel the delay.
 * Leaving this budget or rotating the activity cancels that request. */
@Composable
internal fun RatingHost(vm: BudgetViewModel, setup: SetupSession, content: @Composable () -> Unit) {
    val activity = LocalActivity.current
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    var pending by remember { mutableStateOf(false) }
    val signal = remember { { pending = true } }
    if (pending && activity != null) LaunchedEffect(activity) {
        try {
            val prefs = activity.getSharedPreferences("app-rating", Context.MODE_PRIVATE)
            if (prefs.getBoolean("requested", false)) return@LaunchedEffect
            delay(1500)
            requestRating(ready = {
                val state = vm.state.value
                val budget = state.budget
                budget != null && !state.loading && !state.busy && state.error == null && setup.flow == null &&
                    !isPracticeBudget(budget) && !isSampleBudget(budget) &&
                    lifecycle.currentState == Lifecycle.State.RESUMED && activity.hasWindowFocus() &&
                    !prefs.getBoolean("requested", false)
            }, prepare = {
                val manager = ReviewManagerFactory.create(activity.applicationContext)
                val info = suspendCancellableCoroutine { continuation ->
                    manager.requestReviewFlow().addOnCompleteListener { task ->
                        continuation.resume(if (task.isSuccessful) task.result else null)
                    }
                }
                if (info == null) null else ({ manager.launchReviewFlow(activity, info); Unit })
            }, markRequested = {
                // Play may suppress the sheet. Never infer whether the person left a rating.
                prefs.edit().putBoolean("requested", true).apply()
            })
        } catch (cancel: kotlinx.coroutines.CancellationException) {
            throw cancel
        } catch (_: RuntimeException) {
            // Play Store may be unavailable on this device.
        } finally {
            pending = false
        }
    }
    CompositionLocalProvider(LocalRating provides signal, content = content)
}
