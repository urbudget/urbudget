package app.urbudget.nativeapp

import android.content.Context
import android.content.res.Configuration
import android.view.View
import androidx.appcompat.app.AppCompatDelegate
import androidx.core.os.LocaleListCompat
import java.util.Locale

/**
 * The app's language (docs/LOCALIZATION.md): System, English, Arabic, Spanish, German, French,
 * Brazilian Portuguese or Japanese, kept as Android's per-app language so the choice also shows
 * in the system's app-language settings from Android 13. System is the empty locale list; below
 * Android 13 AppCompat stores the choice itself.
 */
object AppLanguage {
    const val SYSTEM = "system"

    /** What Settings shows as chosen: "system", "en", "ar", "es", "de", "fr", "pt-BR" or "ja". */
    fun choice(): String {
        val chosen = AppCompatDelegate.getApplicationLocales()
        if (chosen.isEmpty) return SYSTEM
        return normalize(chosen[0]?.toLanguageTag() ?: chosen[0]?.language ?: "en")
    }

    /** Maps a language tag to one of UrBudget's canonical language codes. */
    fun normalize(tag: String): String {
        val parts = tag.lowercase(Locale.ROOT).replace('_', '-').split('-')
        return when (parts.firstOrNull()) {
            "ar" -> "ar"
            "es" -> "es"
            "de" -> "de"
            "fr" -> "fr"
            "pt" -> "pt-BR"
            "ja" -> "ja"
            "ko" -> "ko"
            "it" -> "it"
            "tr" -> "tr"
            "pl" -> "pl"
            "ru" -> "ru"
            "zh" -> if (parts.drop(1).any { it in setOf("hant", "tw", "hk", "mo") }) "zh-Hant" else "zh-Hans"
            else -> "en"
        }
    }

    /** Locale for formatting dates and resources in [code], keeping Western digits for Arabic. */
    fun localeFor(code: String): Locale = when (normalize(code)) {
        "ar" -> Locale.forLanguageTag("ar-u-nu-latn")
        "es" -> Locale.forLanguageTag("es")
        "de" -> Locale.forLanguageTag("de")
        "fr" -> Locale.forLanguageTag("fr")
        "pt-BR" -> Locale.forLanguageTag("pt-BR")
        "ja" -> Locale.forLanguageTag("ja")
        "ko" -> Locale.forLanguageTag("ko")
        "it" -> Locale.forLanguageTag("it")
        "tr" -> Locale.forLanguageTag("tr")
        "pl" -> Locale.forLanguageTag("pl")
        "ru" -> Locale.forLanguageTag("ru")
        "zh-Hans" -> Locale.forLanguageTag("zh-Hans")
        "zh-Hant" -> Locale.forLanguageTag("zh-Hant")
        else -> Locale.ENGLISH
    }

    /** Switches the app to "system" or a canonical language code. The activity updates in place. */
    fun choose(choice: String) {
        AppCompatDelegate.setApplicationLocales(if (choice == SYSTEM) LocaleListCompat.getEmptyLocaleList() else LocaleListCompat.forLanguageTags(choice))
    }

    /**
     * Brings the code below the screens up to [configuration], the activity's: the words reports and
     * messages use, month names, and amounts kept left to right inside right-to-left text. Returns
     * the language the interface resolved to, from the strings actually in use.
     */
    fun apply(application: Context, configuration: Configuration): String {
        val resources = application.createConfigurationContext(configuration).resources
        Words.source = ResourceWords(resources)
        val code = resources.getString(R.string.language_code)
        Money.useInterface(localeFor(code), configuration.layoutDirection == View.LAYOUT_DIRECTION_RTL)
        keepWesternDigits()
        // The widgets, shortcuts and tile are written in the app's language: a switch writes them again.
        if (applied != null && applied != code) app.urbudget.nativeapp.widgets.WidgetRefresher.request(application)
        applied = code
        return code
    }

    /** The language last applied, to tell a switch from any other configuration change. */
    @Volatile private var applied: String? = null

    /**
     * Arabic shows the same Western digits as the budget (docs/LOCALIZATION.md), including where
     * Android and Material format numbers themselves (the date picker's days). Android resets the
     * default locale on every configuration change, so this runs after each one.
     */
    fun keepWesternDigits() {
        val format = Locale.getDefault(Locale.Category.FORMAT)
        if (format.language != "ar" || format.getUnicodeLocaleType("nu") == "latn") return
        Locale.setDefault(Locale.Category.FORMAT, Locale.Builder().setLocale(format).setUnicodeLocaleKeyword("nu", "latn").build())
    }

    /**
     * The locale a date picker draws in, as the iPhone's `Locale.app`: the app's [language] (its month
     * and day names) with the [device]'s region (the first day of the week: Monday for a UK phone in
     * English, Sunday for a Saudi one in Arabic, where the bare language would say Sunday and Saturday),
     * the person's own first day of the week where they chose one (Android 14's regional preferences,
     * the `fw` keyword), Western digits and the Gregorian calendar the budget's days are on.
     */
    fun calendarLocale(language: Locale, device: Locale): Locale = runCatching {
        val builder = Locale.Builder().setLanguage(language.language).setScript(language.script)
            .setRegion(device.country.ifEmpty { language.country })
            .setUnicodeLocaleKeyword("ca", "gregory").setUnicodeLocaleKeyword("nu", "latn")
        device.getUnicodeLocaleType("fw")?.let { day -> runCatching { builder.setUnicodeLocaleKeyword("fw", day) } }
        builder.build()
    }.getOrElse { Locale.Builder().setLocale(language).setUnicodeLocaleKeyword("nu", "latn").build() }
}
