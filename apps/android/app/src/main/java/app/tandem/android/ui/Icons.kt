package app.tandem.android.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * One drawing on a 24 x 24 grid. Like the logo it has two parts: a soft [body]
 * and a solid mark, given as a [stroke] and a [fill] path. Any may be empty.
 */
class Glyph(body: String, stroke: String, fill: String, val turn: Float = 0f) {
    val body: Path? by lazy { parse(body) }
    val stroke: Path? by lazy { parse(stroke) }
    val fill: Path? by lazy { parse(fill) }

    private fun parse(d: String): Path? = if (d.isEmpty()) null else PathParser().parsePathString(d).toPath()
}

/** How an icon is drawn. */
enum class Look {
    /** Body in the theme color, see-through; mark on top. */
    Soft,

    /** Outlines only: tabs that aren't selected. */
    Line,

    /** Body filled, mark cut out of it: the selected tab. */
    Solid,
}

/**
 * Twyn's own icon. [color] draws the mark (and everything, in Line and Solid);
 * [tint] is the body's color in Soft. Without a tint the body is a fainter [color].
 */
@Composable
fun Ic(
    g: Glyph,
    size: Dp = 24.dp,
    color: Color = LocalContentColor.current,
    tint: Color? = null,
    look: Look = Look.Soft,
    modifier: Modifier = Modifier,
) {
    // Cutting the mark out needs a layer of its own.
    val layer = if (look == Look.Solid) Modifier.graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen) else Modifier
    Canvas(modifier.size(size).then(layer)) {
        val k = this.size.width / 24f
        withTransform({
            scale(k, k, Offset.Zero)
            if (g.turn != 0f) rotate(g.turn, Offset(12f, 12f))
        }) {
            when (look) {
                Look.Soft -> {
                    g.body?.let { drawPath(it, tint ?: color, alpha = if (tint != null) 0.62f else 0.34f) }
                    mark(g, color, 2f)
                }
                Look.Line -> {
                    g.body?.let { drawPath(it, color, style = pen(1.8f)) }
                    mark(g, color, 1.8f)
                }
                Look.Solid -> {
                    g.body?.let { drawPath(it, color) }
                    mark(g, Color.Black, 2f, BlendMode.DstOut)
                }
            }
        }
    }
}

private fun pen(w: Float) = Stroke(w, cap = StrokeCap.Round, join = StrokeJoin.Round)

private fun DrawScope.mark(g: Glyph, color: Color, w: Float, blend: BlendMode = BlendMode.SrcOver) {
    g.stroke?.let { drawPath(it, color, style = pen(w), blendMode = blend) }
    g.fill?.let { drawPath(it, color, blendMode = blend) }
}

/** The set. The Windows app has the same drawings in src/lib/Icon.svelte. */
object Ico {
    val Home = Glyph(
        body = "M 12 3 c 0.9 0 1.8 0.3 2.5 0.9 l 4.4 3.8 c 1 0.9 1.6 2.1 1.6 3.5 V 16 a 5 5 0 0 1 -5 5 h -7 a 5 5 0 0 1 -5 -5 v -4.8 c 0 -1.4 0.6 -2.6 1.6 -3.5 l 4.4 -3.8 C 10.2 3.3 11.1 3 12 3 z",
        stroke = "M 9.6 16.4 h 4.8",
        fill = "",
    )
    val History = Glyph(
        body = "M 3 12 a 9 9 0 1 0 18 0 a 9 9 0 1 0 -18 0 z",
        stroke = "M 12 7.4 v 4.2 c 0 0.4 0.2 0.7 0.5 1 l 2.5 1.9",
        fill = "",
    )
    val Touchpad = Glyph(
        body = "M 8 4 h 8 a 5.5 5.5 0 0 1 5.5 5.5 v 5 a 5.5 5.5 0 0 1 -5.5 5.5 h -8 a 5.5 5.5 0 0 1 -5.5 -5.5 v -5 a 5.5 5.5 0 0 1 5.5 -5.5 z",
        stroke = "",
        fill = "M 10.1 8.6 c -0.3 -0.8 0.5 -1.6 1.3 -1.3 l 5.3 2 c 0.9 0.3 0.9 1.6 0 1.9 l -1.9 0.7 c -0.3 0.1 -0.5 0.3 -0.6 0.6 l -0.7 1.9 c -0.3 0.9 -1.6 0.9 -1.9 0 z",
    )
    val Settings = Glyph(
        body = "M 6.3 3.6 h 11.4 a 3.8 3.8 0 0 1 3.8 3.8 v 0 a 3.8 3.8 0 0 1 -3.8 3.8 h -11.4 a 3.8 3.8 0 0 1 -3.8 -3.8 v 0 a 3.8 3.8 0 0 1 3.8 -3.8 z M 6.3 12.8 h 11.4 a 3.8 3.8 0 0 1 3.8 3.8 v 0 a 3.8 3.8 0 0 1 -3.8 3.8 h -11.4 a 3.8 3.8 0 0 1 -3.8 -3.8 v 0 a 3.8 3.8 0 0 1 3.8 -3.8 z",
        stroke = "",
        fill = "M 15.7 7.4 a 1.9 1.9 0 1 0 3.8 0 a 1.9 1.9 0 1 0 -3.8 0 z M 4.5 16.6 a 1.9 1.9 0 1 0 3.8 0 a 1.9 1.9 0 1 0 -3.8 0 z",
    )
    val Send = Glyph(
        body = "M 2.8 7.6 h 3.2 a 1.2 1.2 0 0 1 1.2 1.2 v 0 a 1.2 1.2 0 0 1 -1.2 1.2 h -3.2 a 1.2 1.2 0 0 1 -1.2 -1.2 v 0 a 1.2 1.2 0 0 1 1.2 -1.2 z M 2.4 14 h 3.6 a 1.2 1.2 0 0 1 1.2 1.2 v 0 a 1.2 1.2 0 0 1 -1.2 1.2 h -3.6 a 1.2 1.2 0 0 1 -1.2 -1.2 v 0 a 1.2 1.2 0 0 1 1.2 -1.2 z",
        stroke = "",
        fill = "M 10.4 4.5 l 9.9 5.2 c 1.9 1 1.9 3.6 0 4.6 l -9.9 5.2 c -1.9 1 -4 -0.8 -3.4 -2.8 l 1 -3.2 c 0.1 -0.3 0.4 -0.5 0.7 -0.5 h 4.1 a 1 1 0 0 0 0 -2 H 8.7 c -0.3 0 -0.6 -0.2 -0.7 -0.5 l -1 -3.2 c -0.6 -2 1.5 -3.8 3.4 -2.8 z",
    )
    val Clip = Glyph(
        body = "M 9.4 4 h 5.2 a 5.2 5.2 0 0 1 5.2 5.2 v 6.6 a 5.2 5.2 0 0 1 -5.2 5.2 h -5.2 a 5.2 5.2 0 0 1 -5.2 -5.2 v -6.6 a 5.2 5.2 0 0 1 5.2 -5.2 z",
        stroke = "M 8.8 13.4 h 6.4",
        fill = "M 10.1 2.2 h 3.8 a 2.3 2.3 0 0 1 2.3 2.3 v 0 a 2.3 2.3 0 0 1 -2.3 2.3 h -3.8 a 2.3 2.3 0 0 1 -2.3 -2.3 v 0 a 2.3 2.3 0 0 1 2.3 -2.3 z",
    )
    val File = Glyph(
        body = "M 9.5 2.8 h 3.7 c 1 0 2 0.4 2.7 1.1 l 2.5 2.5 c 0.7 0.7 1.1 1.7 1.1 2.7 v 7.1 a 5 5 0 0 1 -5 5 h -5 a 5 5 0 0 1 -5 -5 V 7.8 a 5 5 0 0 1 5 -5 z",
        stroke = "M 13.6 3.4 v 2.8 a 2.8 2.8 0 0 0 2.8 2.8 h 2.6 M 8.8 15.6 h 5",
        fill = "",
    )
    val Image = Glyph(
        body = "M 8.4 3.8 h 7.2 a 5.6 5.6 0 0 1 5.6 5.6 v 5.2 a 5.6 5.6 0 0 1 -5.6 5.6 h -7.2 a 5.6 5.6 0 0 1 -5.6 -5.6 v -5.2 a 5.6 5.6 0 0 1 5.6 -5.6 z",
        stroke = "M 5 17.2 l 3.2 -3.4 a 2.3 2.3 0 0 1 3.3 0 l 1.7 1.8 0.6 -0.6 a 2.3 2.3 0 0 1 3.2 0 l 2 1.9",
        fill = "M 14 8.8 a 1.6 1.6 0 1 0 3.2 0 a 1.6 1.6 0 1 0 -3.2 0 z",
    )
    val Shot = Glyph(
        body = "M 7.2 12 a 4.8 4.8 0 1 0 9.6 0 a 4.8 4.8 0 1 0 -9.6 0 z",
        stroke = "M 3.5 8.8 V 8 A 4.5 4.5 0 0 1 8 3.5 h 0.8 M 15.2 3.5 h 0.8 A 4.5 4.5 0 0 1 20.5 8 v 0.8 M 20.5 15.2 v 0.8 a 4.5 4.5 0 0 1 -4.5 4.5 h -0.8 M 8.8 20.5 H 8 A 4.5 4.5 0 0 1 3.5 16 v -0.8",
        fill = "",
    )
    val Scan = Glyph(
        body = "M 10.6 7.6 h 2.8 a 3 3 0 0 1 3 3 v 2.8 a 3 3 0 0 1 -3 3 h -2.8 a 3 3 0 0 1 -3 -3 v -2.8 a 3 3 0 0 1 3 -3 z",
        stroke = "M 3.5 8.8 V 8 A 4.5 4.5 0 0 1 8 3.5 h 0.8 M 15.2 3.5 h 0.8 A 4.5 4.5 0 0 1 20.5 8 v 0.8 M 20.5 15.2 v 0.8 a 4.5 4.5 0 0 1 -4.5 4.5 h -0.8 M 8.8 20.5 H 8 A 4.5 4.5 0 0 1 3.5 16 v -0.8",
        fill = "",
    )
    val Bell = Glyph(
        body = "M 12 2.8 a 6.4 6.4 0 0 0 -6.4 6.4 v 2.5 c 0 0.9 -0.3 1.7 -0.8 2.4 l -0.4 0.6 c -1 1.4 0 3.3 1.7 3.3 h 11.8 c 1.7 0 2.7 -1.9 1.7 -3.3 l -0.4 -0.6 c -0.5 -0.7 -0.8 -1.5 -0.8 -2.4 V 9.2 A 6.4 6.4 0 0 0 12 2.8 z",
        stroke = "M 9.9 20.8 c 1.3 0.6 2.9 0.6 4.2 0",
        fill = "",
    )
    val Search = Glyph(
        body = "M 3.6 10.8 a 7.2 7.2 0 1 0 14.4 0 a 7.2 7.2 0 1 0 -14.4 0 z",
        stroke = "M 16.4 16.4 l 3.8 3.8",
        fill = "",
    )
    val Refresh = Glyph(
        body = "",
        stroke = "M 19.8 10.3 A 8 8 0 0 0 5.5 7.5 M 4.2 13.7 a 8 8 0 0 0 14.3 2.8 M 5.2 3.7 v 2.7 c 0 0.7 0.5 1.2 1.2 1.2 h 2.7 M 18.8 20.3 v -2.7 c 0 -0.7 -0.5 -1.2 -1.2 -1.2 h -2.7",
        fill = "",
    )
    val Keyboard = Glyph(
        body = "M 7.2 5 h 9.6 a 5 5 0 0 1 5 5 v 4 a 5 5 0 0 1 -5 5 h -9.6 a 5 5 0 0 1 -5 -5 v -4 a 5 5 0 0 1 5 -5 z",
        stroke = "M 8.6 15 h 6.8",
        fill = "M 5.8 10 a 1.2 1.2 0 1 0 2.4 0 a 1.2 1.2 0 1 0 -2.4 0 z M 10.8 10 a 1.2 1.2 0 1 0 2.4 0 a 1.2 1.2 0 1 0 -2.4 0 z M 15.8 10 a 1.2 1.2 0 1 0 2.4 0 a 1.2 1.2 0 1 0 -2.4 0 z",
    )
    val Pc = Glyph(
        body = "M 7.1 3.2 h 9.8 a 4.6 4.6 0 0 1 4.6 4.6 v 4 a 4.6 4.6 0 0 1 -4.6 4.6 h -9.8 a 4.6 4.6 0 0 1 -4.6 -4.6 v -4 a 4.6 4.6 0 0 1 4.6 -4.6 z",
        stroke = "M 8.4 20.6 h 7.2",
        fill = "",
    )
    val Folder = Glyph(
        body = "M 2.8 8.4 A 4.6 4.6 0 0 1 7.4 3.8 h 1.5 c 1.1 0 2.1 0.4 2.9 1.2 l 0.5 0.5 c 0.6 0.6 1.3 0.9 2.1 0.9 h 2.2 a 4.6 4.6 0 0 1 4.6 4.6 v 4.6 a 4.6 4.6 0 0 1 -4.6 4.6 H 7.4 a 4.6 4.6 0 0 1 -4.6 -4.6 z",
        stroke = "M 7.6 15.8 h 4.2",
        fill = "",
    )
    val Battery = Glyph(
        body = "M 6.6 6.6 h 7.8 a 4.4 4.4 0 0 1 4.4 4.4 v 2 a 4.4 4.4 0 0 1 -4.4 4.4 h -7.8 a 4.4 4.4 0 0 1 -4.4 -4.4 v -2 a 4.4 4.4 0 0 1 4.4 -4.4 z",
        stroke = "M 21.8 10.8 v 2.4 M 7 10.8 v 2.4 M 10.5 10.8 v 2.4",
        fill = "",
    )
    val Copy = Glyph(
        body = "M 12.8 8.4 h 3.6 a 4.4 4.4 0 0 1 4.4 4.4 v 3.6 a 4.4 4.4 0 0 1 -4.4 4.4 h -3.6 a 4.4 4.4 0 0 1 -4.4 -4.4 v -3.6 a 4.4 4.4 0 0 1 4.4 -4.4 z",
        stroke = "M 5.5 15.3 A 4 4 0 0 1 3.2 11.7 V 7.6 a 4.4 4.4 0 0 1 4.4 -4.4 h 4.1 a 4 4 0 0 1 3.6 2.3",
        fill = "",
    )
    val Link = Glyph(
        body = "",
        stroke = "M 3 12 a 5.6 5.6 0 1 0 11.2 0 a 5.6 5.6 0 1 0 -11.2 0 z M 9.8 12 a 5.6 5.6 0 1 0 11.2 0 a 5.6 5.6 0 1 0 -11.2 0 z",
        fill = "",
    )
    val Chevron = Glyph(
        body = "",
        stroke = "M 9.8 6.9 l 4.3 4.2 a 1.3 1.3 0 0 1 0 1.8 l -4.3 4.2",
        fill = "",
    )
    val X = Glyph(
        body = "",
        stroke = "M 7.6 7.6 l 8.8 8.8 M 16.4 7.6 l -8.8 8.8",
        fill = "",
    )
    val Check = Glyph(
        body = "",
        stroke = "M 5.8 12.7 l 3.4 3.3 c 0.5 0.5 1.2 0.5 1.7 0 l 7.3 -7.4",
        fill = "",
    )
    val Left = Glyph(
        body = "",
        stroke = "M 18.6 12 H 6 M 10.6 6.9 6.3 11 a 1.4 1.4 0 0 0 0 2 l 4.3 4.1",
        fill = "",
    )
    val Up = Glyph(
        body = "",
        stroke = "M 18.6 12 H 6 M 10.6 6.9 6.3 11 a 1.4 1.4 0 0 0 0 2 l 4.3 4.1",
        fill = "",
        turn = 90f,
    )
    val Right = Glyph(
        body = "",
        stroke = "M 18.6 12 H 6 M 10.6 6.9 6.3 11 a 1.4 1.4 0 0 0 0 2 l 4.3 4.1",
        fill = "",
        turn = 180f,
    )
    val Down = Glyph(
        body = "",
        stroke = "M 18.6 12 H 6 M 10.6 6.9 6.3 11 a 1.4 1.4 0 0 0 0 2 l 4.3 4.1",
        fill = "",
        turn = 270f,
    )
    val Play = Glyph(
        body = "",
        stroke = "M 16.6 7.2 v 9.6 M 20.6 7.2 v 9.6",
        fill = "M 3.2 7.6 v 8.8 c 0 1.4 1.5 2.2 2.6 1.4 l 6.2 -4.4 c 1 -0.7 1 -2.1 0 -2.8 l -6.2 -4.4 c -1.1 -0.8 -2.6 0 -2.6 1.4 z",
    )
    val Next = Glyph(
        body = "",
        stroke = "M 18 7.2 v 9.6",
        fill = "M 5.4 7.6 v 8.8 c 0 1.4 1.5 2.2 2.6 1.4 l 6.2 -4.4 c 1 -0.7 1 -2.1 0 -2.8 l -6.2 -4.4 c -1.1 -0.8 -2.6 0 -2.6 1.4 z",
    )
    val Prev = Glyph(
        body = "",
        stroke = "M 18 7.2 v 9.6",
        fill = "M 5.4 7.6 v 8.8 c 0 1.4 1.5 2.2 2.6 1.4 l 6.2 -4.4 c 1 -0.7 1 -2.1 0 -2.8 l -6.2 -4.4 c -1.1 -0.8 -2.6 0 -2.6 1.4 z",
        turn = 180f,
    )
    val VolumeDown = Glyph(
        body = "",
        stroke = "M 17 12 h 4",
        fill = "M 3 10.8 c 0 -1.1 0.9 -2 2 -2 h 1.5 c 0.5 0 0.9 -0.2 1.3 -0.5 l 3 -2.5 c 1 -0.8 2.5 -0.1 2.5 1.2 v 10 c 0 1.3 -1.5 2 -2.5 1.2 l -3 -2.5 c -0.4 -0.3 -0.8 -0.5 -1.3 -0.5 H 5 c -1.1 0 -2 -0.9 -2 -2 z",
    )
    val VolumeUp = Glyph(
        body = "",
        stroke = "M 16.8 12 h 4.4 M 19 9.8 v 4.4",
        fill = "M 3 10.8 c 0 -1.1 0.9 -2 2 -2 h 1.5 c 0.5 0 0.9 -0.2 1.3 -0.5 l 3 -2.5 c 1 -0.8 2.5 -0.1 2.5 1.2 v 10 c 0 1.3 -1.5 2 -2.5 1.2 l -3 -2.5 c -0.4 -0.3 -0.8 -0.5 -1.3 -0.5 H 5 c -1.1 0 -2 -0.9 -2 -2 z",
    )
    val Mute = Glyph(
        body = "",
        stroke = "M 17.4 10.2 l 3.6 3.6 M 21 10.2 l -3.6 3.6",
        fill = "M 3 10.8 c 0 -1.1 0.9 -2 2 -2 h 1.5 c 0.5 0 0.9 -0.2 1.3 -0.5 l 3 -2.5 c 1 -0.8 2.5 -0.1 2.5 1.2 v 10 c 0 1.3 -1.5 2 -2.5 1.2 l -3 -2.5 c -0.4 -0.3 -0.8 -0.5 -1.3 -0.5 H 5 c -1.1 0 -2 -0.9 -2 -2 z",
    )
    val Trash = Glyph(
        body = "M 6.2 8.2 h 11.6 l -0.7 8.9 a 4.4 4.4 0 0 1 -4.4 4.1 h -1.4 a 4.4 4.4 0 0 1 -4.4 -4.1 z",
        stroke = "M 4.6 6.2 h 14.8 M 9.8 3.2 h 4.4",
        fill = "",
    )
    val Wifi = Glyph(
        body = "",
        stroke = "M 3.2 9.4 c 4.9 -4.5 12.7 -4.5 17.6 0 M 6.6 13.3 c 3 -2.7 7.8 -2.7 10.8 0",
        fill = "M 10.3 17.4 a 1.7 1.7 0 1 0 3.4 0 a 1.7 1.7 0 1 0 -3.4 0 z",
    )
    val Download = Glyph(
        body = "M 8.2 9.4 h 7.6 a 4.8 4.8 0 0 1 4.8 4.8 v 2 a 4.8 4.8 0 0 1 -4.8 4.8 h -7.6 a 4.8 4.8 0 0 1 -4.8 -4.8 v -2 a 4.8 4.8 0 0 1 4.8 -4.8 z",
        stroke = "M 12 3.4 v 10.8 M 7.9 11.2 l 2.9 3.3 a 1.6 1.6 0 0 0 2.4 0 l 2.9 -3.3",
        fill = "",
    )
}
