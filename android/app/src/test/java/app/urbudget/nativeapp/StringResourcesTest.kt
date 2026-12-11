package app.urbudget.nativeapp

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Every translation must say everything English says, keep every argument, and cover its plural forms. */
class StringResourcesTest {
    private val english = StringFile.of("values")
    private val arabic = StringFile.of("values-ar")
    private data class LocaleSpec(val folder: String, val quantities: List<String>, val zeroUsesOne: Boolean = false, val oneNeedsCount: Boolean = false)
    private val locales = listOf(
        LocaleSpec("values-ar", listOf("zero", "one", "two", "few", "many", "other")),
        LocaleSpec("values-es", listOf("one", "other")),
        LocaleSpec("values-de", listOf("one", "other")),
        LocaleSpec("values-fr", listOf("one", "other"), zeroUsesOne = true),
        LocaleSpec("values-pt-rBR", listOf("one", "other"), zeroUsesOne = true),
        LocaleSpec("values-ja", listOf("other")),
        LocaleSpec("values-ko", listOf("other")),
        LocaleSpec("values-it", listOf("one", "other")),
        LocaleSpec("values-tr", listOf("one", "other")),
        LocaleSpec("values-pl", listOf("one", "few", "many", "other")),
        LocaleSpec("values-ru", listOf("one", "few", "many", "other"), oneNeedsCount = true),
        LocaleSpec("values-b+zh+Hans", listOf("other")),
        LocaleSpec("values-b+zh+Hant", listOf("other")),
    )
    private val argument = Regex("%(?:(\\d+)\\$)?([-#+0,(]*\\d*(?:\\.\\d+)?)([a-zA-Z%])")

    /** The arguments a string formats, as "%1\$s"; "%%" is a literal percent sign, not one. */
    private fun arguments(text: String): Set<String> = argument.findAll(text).filter { it.groupValues[3] != "%" }.map { it.value }.toSet()

    private fun problems(check: (MutableList<String>) -> Unit): List<String> = mutableListOf<String>().also(check)

    @Test fun everyStringIsTranslated() {
        for (spec in locales) {
            val file = StringFile.of(spec.folder)
            val missing = english.strings.keys.filter { it !in english.fixed && it !in file.strings } +
                english.plurals.keys.filter { it !in file.plurals }
            assertEquals("Strings missing in ${spec.folder}", emptyList<String>(), missing)
            val extra = file.strings.keys.filter { it !in english.strings || it in english.fixed } +
                file.plurals.keys.filter { it !in english.plurals }
            assertEquals("Extra strings in ${spec.folder}", emptyList<String>(), extra)
        }
    }

    @Test fun noTranslationIsEmpty() {
        for (spec in locales) {
            val file = StringFile.of(spec.folder)
            val empty = file.strings.filterValues { it.isBlank() }.keys +
                file.plurals.flatMap { (name, forms) -> forms.filterValues { it.isBlank() }.keys.map { "$name/$it" } }
            assertEquals("Empty strings in ${spec.folder}", emptyList<String>(), empty.toList())
        }
    }

    @Test fun argumentsAreKept() {
        for (spec in locales) {
            val file = StringFile.of(spec.folder)
            val wrong = problems { out ->
                english.strings.forEach { (name, text) ->
                    val translated = file.strings[name] ?: return@forEach
                    if (arguments(text) != arguments(translated)) out += "${spec.folder}/$name: ${arguments(text)} became ${arguments(translated)}"
                }
                english.plurals.forEach { (name, forms) ->
                    val all = forms.values.flatMap(::arguments).toSet()
                    file.plurals[name]?.forEach { (quantity, text) ->
                        val kept = arguments(text)
                        val canDropCount = if (spec.folder == "values-ar") quantity in setOf("zero", "one", "two") else !spec.zeroUsesOne && !spec.oneNeedsCount && quantity == "one"
                        val needed = if (canDropCount) all - "%1\$s" else all
                        if (!kept.containsAll(needed) || !all.containsAll(kept)) out += "${spec.folder}/$name/$quantity: $all became $kept"
                    }
                }
            }
            assertEquals(emptyList<String>(), wrong)
        }
    }

    @Test fun argumentsAreNumberedTextSoTranslationsCanReorderThem() {
        val wrong = problems { out ->
            (english.strings + english.plurals.flatMap { (name, forms) -> forms.map { "$name/${it.key}" to it.value } }).forEach { (name, text) ->
                argument.findAll(text).filter { it.groupValues[3] != "%" }.forEach { match ->
                    if (match.groupValues[1].isEmpty() || match.groupValues[3] != "s" || match.groupValues[2].isNotEmpty()) out += "$name: ${match.value}"
                }
            }
        }
        assertEquals("Use %1\$s-style arguments only", emptyList<String>(), wrong)
    }

    @Test fun pluralsCoverEveryQuantity() {
        val wrong = problems { out ->
            english.plurals.forEach { (name, forms) -> if (!forms.keys.containsAll(listOf("one", "other"))) out += "$name: English has ${forms.keys}" }
            for (spec in locales) {
                val file = StringFile.of(spec.folder)
                file.plurals.forEach { (name, forms) ->
                    if (!forms.keys.containsAll(spec.quantities)) out += "${spec.folder}/$name: has ${forms.keys}, needs ${spec.quantities}"
                }
            }
        }
        assertEquals(emptyList<String>(), wrong)
    }

    /**
     * An Arabic string starts with an Arabic word, so a Latin name or brand at its head can't turn the
     * line left to right; arguments are isolated and don't count. Arrows point the way Arabic reads.
     */
    @Test fun arabicReadsRightToLeft() {
        val isolated = Regex("[\u2066\u2067\u2068][^\u2069]*\u2069")
        val bareFigure = Regex("\\d[\\d,.]*\\s?[-%+]|[-+]\\d")
        val argumentText = Regex("%\\d+\\\$s")
        val codes = arabic.strings.keys.filter { it == "language_code" || it.startsWith("date_pattern_") }
        val texts = arabic.strings - codes + arabic.plurals.flatMap { (name, forms) -> forms.map { "$name/${it.key}" to it.value } }
        val wrong = problems { out ->
            texts.forEach { (name, text) ->
                val outside = text.replace(isolated, "")
                if ('→' in text) out += "$name points right: $text"
                if (bareFigure.containsMatchIn(outside.replace(argumentText, ""))) out += "$name has a figure to isolate: $text"
                val first = outside.firstOrNull { it.isLetter() } ?: return@forEach
                if (Character.getDirectionality(first) != Character.DIRECTIONALITY_RIGHT_TO_LEFT_ARABIC) out += "$name starts left to right: $text"
            }
        }
        assertTrue(wrong.joinToString("\n"), wrong.isEmpty())
    }
}
