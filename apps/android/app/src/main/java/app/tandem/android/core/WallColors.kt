package app.tandem.android.core

import android.graphics.Bitmap
import kotlin.math.abs
import kotlin.math.cbrt
import kotlin.math.pow
import kotlin.math.roundToInt

/**
 * How bright a wallpaper is, and an accent color picked from it. The same method
 * as the Windows app (src-tauri/src/wallpaper.rs), so both pick the same color.
 */
object WallColors {
    private const val SKY = 0xFF78AEF5.toInt()

    /** Brightness from 0 (black) to 1 (white), and the accent as an ARGB color. */
    fun analyze(src: Bitmap): Pair<Float, Int> {
        val n = 48
        val px = IntArray(n * n)
        Bitmap.createScaledBitmap(src, n, n, true).getPixels(px, 0, n, 0, 0, n, n)
        return analyze(px)
    }

    fun analyze(px: IntArray): Pair<Float, Int> {
        val light = FloatArray(px.size)
        // 24 hue buckets, weighted by how colorful each pixel is.
        val weight = FloatArray(24)
        val sum = Array(24) { FloatArray(3) }
        px.forEachIndexed { i, p ->
            val c = intArrayOf((p shr 16) and 255, (p shr 8) and 255, p and 255)
            light[i] = lightness(luminance(c[0], c[1], c[2]))
            val (h, s, v) = hsv(c[0], c[1], c[2])
            if (s >= 0.18f && v >= 0.18f) {
                val bin = (h / 15f).toInt().coerceIn(0, 23)
                val w = s * v
                weight[bin] += w
                for (k in 0..2) sum[bin][k] += c[k] * w
            }
        }
        light.sort()
        val bright = light[light.size * 8 / 10]
        val best = weight.indices.maxBy { weight[it] }
        // Hardly any color (a gray or black-and-white picture): the default accent.
        if (weight[best] < 1.5f) return bright to SKY
        val avg = sum[best].map { (it / weight[best]).roundToInt().coerceIn(0, 255) }
        return bright to safeAccent(avg[0], avg[1], avg[2])
    }

    /**
     * Keeps the hue, tames the saturation and sets the lightness so that dark text
     * on the accent, and the accent on a dark card, stay readable.
     */
    fun safeAccent(r: Int, g: Int, b: Int): Int {
        val h = hsv(r, g, b).first
        val max = maxOf(r, g, b) / 255f
        val min = minOf(r, g, b) / 255f
        val l0 = (max + min) / 2
        val s0 = if (max == min) 0f else (max - min) / (1 - abs(2 * l0 - 1))
        val s = s0.coerceIn(0.4f, 0.75f)
        var l = l0.coerceIn(0.35f, 0.85f)
        var c = rgb(h, s, l)
        repeat(60) {
            val y = luminance(c[0], c[1], c[2])
            if (y < 0.25f) l += 0.01f else if (y > 0.6f) l -= 0.01f else return argb(c)
            c = rgb(h, s, l.coerceIn(0f, 1f))
        }
        return argb(c)
    }

    private fun argb(c: IntArray) = (255 shl 24) or (c[0] shl 16) or (c[1] shl 8) or c[2]

    private fun linear(c: Int): Float = (c / 255f).let { if (it <= 0.04045f) it / 12.92f else ((it + 0.055f) / 1.055f).pow(2.4f) }

    /** WCAG relative luminance. */
    fun luminance(r: Int, g: Int, b: Int) = 0.2126f * linear(r) + 0.7152f * linear(g) + 0.0722f * linear(b)

    /** Perceived lightness (CIE L*), 0 to 1. */
    private fun lightness(y: Float) = ((if (y <= 216f / 24389f) y * 24389f / 27f else 116f * cbrt(y) - 16f) / 100f).coerceIn(0f, 1f)

    private fun hsv(ri: Int, gi: Int, bi: Int): Triple<Float, Float, Float> {
        val r = ri / 255f
        val g = gi / 255f
        val b = bi / 255f
        val max = maxOf(r, g, b)
        val d = max - minOf(r, g, b)
        val h = when {
            d == 0f -> 0f
            max == r -> 60f * ((g - b) / d).mod(6f)
            max == g -> 60f * ((b - r) / d + 2f)
            else -> 60f * ((r - g) / d + 4f)
        }
        return Triple(h, if (max == 0f) 0f else d / max, max)
    }

    private fun rgb(h: Float, s: Float, l: Float): IntArray {
        val c = (1 - abs(2 * l - 1)) * s
        val x = c * (1 - abs((h / 60f).mod(2f) - 1))
        val m = l - c / 2
        val v = when ((h / 60f).toInt()) {
            0 -> floatArrayOf(c, x, 0f)
            1 -> floatArrayOf(x, c, 0f)
            2 -> floatArrayOf(0f, c, x)
            3 -> floatArrayOf(0f, x, c)
            4 -> floatArrayOf(x, 0f, c)
            else -> floatArrayOf(c, 0f, x)
        }
        return IntArray(3) { ((v[it] + m) * 255f).roundToInt().coerceIn(0, 255) }
    }
}
