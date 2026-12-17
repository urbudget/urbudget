package app.urbudget.nativeapp

import android.content.res.Resources
import androidx.annotation.PluralsRes
import androidx.annotation.StringRes

/** Where the app's words come from: its string resources, in the language in use. */
interface WordSource {
    fun text(@StringRes id: Int, args: Array<out Any>): String
    fun plural(@PluralsRes id: Int, count: Int, args: Array<out Any>): String
}

/** The string resources of [resources]: the activity's, which follow the app's language on every Android version. */
class ResourceWords(private val resources: Resources) : WordSource {
    override fun text(id: Int, args: Array<out Any>): String = if (args.isEmpty()) resources.getString(id) else resources.getString(id, *args)
    override fun plural(id: Int, count: Int, args: Array<out Any>): String = resources.getQuantityString(id, count, *args)
}

/**
 * The interface's words for code outside composition: report and status text, and the messages
 * raised below the screens. The activity points it at its resources whenever the language changes,
 * unit tests at the English file. Screens use `stringResource` instead.
 *
 * Every argument is text (`%1$s`), never a number the resources would format: Arabic shows the
 * same Western digits as the budget (docs/LOCALIZATION.md), so counts arrive already written.
 */
object Words {
    @Volatile var source: WordSource? = null

    private fun words() = checkNotNull(source) { "The app's words are not loaded yet." }

    operator fun get(@StringRes id: Int, vararg args: Any): String = words().text(id, args)

    /** A counted phrase: the count fills `%1$s` and picks the plural form; `more` fills the arguments after it. */
    fun count(@PluralsRes id: Int, count: Long, vararg more: Any): String = countAs(id, count, Money.count(count), *more)

    /**
     * Names as the interface's language lists them: "Rent, Salary, and Gym" in English, joined with
     * "و" in Arabic (ICU's list formatter, Android 13 and later). Earlier versions, and unit tests, join
     * them with the language's own separator (`list_separator`: "، " in Arabic).
     */
    fun list(items: List<String>): String = when {
        items.size < 2 -> items.firstOrNull().orEmpty()
        android.os.Build.VERSION.SDK_INT >= 33 -> runCatching {
            android.icu.text.ListFormatter.getInstance(Money.interfaceLocale, android.icu.text.ListFormatter.Type.AND, android.icu.text.ListFormatter.Width.WIDE).format(items)
        }.getOrNull() ?: items.joinToString(get(R.string.list_separator))
        else -> items.joinToString(get(R.string.list_separator))
    }

    /** As [count], with the count written as [countText] (grouped, say: "1,234"). */
    fun countAs(@PluralsRes id: Int, count: Long, countText: String, vararg more: Any): String =
        words().plural(id, count.coerceIn(Int.MIN_VALUE.toLong(), Int.MAX_VALUE.toLong()).toInt(), arrayOf(countText, *more))
}
