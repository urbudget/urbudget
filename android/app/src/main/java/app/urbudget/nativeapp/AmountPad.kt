package app.urbudget.nativeapp

import java.math.BigDecimal
import java.math.RoundingMode

/**
 * Digits enter units for whole-unit currencies and hundredths otherwise. An operator starts the next
 * amount (a second one replaces the first), ⌫ takes back the last digit or operator, and = works
 * the sum out. Text is canonical ("12.34 + 5.00"); the screen swaps in the budget's decimal mark.
 */
object AmountPad {
    val operators = listOf("×", "÷", "+", "−")
    private fun isOp(token: String) = token in operators
    private val tokenPattern = Regex("-?\\d[\\d,]*(?:\\.\\d*)?|\\.\\d+|[×÷+−]")
    private val amountPattern = Regex("^(-?)(\\d*)(?:\\.(\\d{0,2}))?$")

    /** Cents as the keypad shows them: 1234 as "12.34". */
    fun show(cents: Long): String {
        val whole = Math.abs(cents) / 100
        val part = (Math.abs(cents) % 100).toString().padStart(2, '0')
        return "${if (cents < 0) "-" else ""}$whole.$part"
    }

    /** An amount as typed ("12.50", "1,200", "7") in cents, or null when it isn't one. */
    fun cents(text: String): Long? {
        val m = amountPattern.matchEntire(text.replace(",", "")) ?: return null
        val (sign, whole, part) = m.destructured
        if (whole.isEmpty() && part.isEmpty()) return null
        // Past what a Long holds is no amount, rather than one that wrapped around.
        val value = runCatching { Math.addExact(Math.multiplyExact(whole.ifEmpty { "0" }.toLongOrNull() ?: return null, 100L), part.padEnd(2, '0').toLong()) }.getOrNull() ?: return null
        return if (sign.isNotEmpty()) -value else value
    }

    fun tokens(text: String): List<String> = tokenPattern.findAll(text).map { it.value }.toList()

    /** What the keypad shows, in cents: × and ÷ before + and −. Null when it ends on an operator or divides by zero. */
    fun value(text: String): Long? {
        val list = tokens(text)
        if (list.isEmpty() || isOp(list.last())) return null
        val values = ArrayList<Long>()
        val ops = ArrayList<String>()
        for (token in list) {
            if (isOp(token)) { ops.add(token); continue }
            val v = cents(token) ?: return null
            val op = ops.lastOrNull()
            if (op == "×" || op == "÷") {
                ops.removeAt(ops.size - 1)
                val left = BigDecimal.valueOf(values.removeAt(values.size - 1))
                if (op == "÷" && v == 0L) return null
                val result = if (op == "×") left.multiply(BigDecimal.valueOf(v)).divide(BigDecimal(100), 0, RoundingMode.HALF_UP)
                    else left.multiply(BigDecimal(100)).divide(BigDecimal.valueOf(v), 0, RoundingMode.HALF_UP)
                values.add(runCatching { result.longValueExact() }.getOrNull() ?: return null)
            } else values.add(v)
        }
        var total = values.first()
        // A sum past what a Long holds doesn't work out (null), rather than wrapping round to another amount.
        for (i in 1 until values.size) total = runCatching { if (ops[i - 1] == "−") Math.subtractExact(total, values[i]) else Math.addExact(total, values[i]) }.getOrNull() ?: return null
        return total
    }

    /** The keypad's text after a key: a digit, an operator, "⌫" or "=". */
    fun press(text: String, key: String, currency: String = ""): String {
        val list = tokens(text)
        val last = list.lastOrNull()
        if (isOp(key)) {
            if (last == null) return text
            return (if (isOp(last)) list.dropLast(1) + key else list + key).joinToString(" ")
        }
        if (key == "=") return value(text)?.let(::show) ?: text
        val hasAmount = last != null && !isOp(last)
        if (!hasAmount && key == "⌫") return list.dropLast(1).joinToString(" ")
        val current = if (hasAmount) cents(list.last()) ?: return text else 0L
        val next = Money.keypadAmount(current, key, currency) ?: return text
        val prefix = if (hasAmount) list.dropLast(1) else list
        return (if (next == 0L && key == "⌫") prefix else prefix + show(next)).joinToString(" ")
    }

    /** Whether the text is a sum still to be worked out. */
    fun isSum(text: String) = tokens(text).any(::isOp)
}
