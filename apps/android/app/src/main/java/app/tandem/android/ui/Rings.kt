package app.tandem.android.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.EaseInOut
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

enum class Mark {
    /** Overlapping and completely still. */
    Linked,

    /** Looking: the PC's ring is dashed, slowly turns and leans in. */
    Waiting,

    /** Not linked and not looking: dashed, nothing moves. */
    Apart,
}

private const val GAP = 20f
private val Lens = "M22.75 7.09A11.25 11.25 0 0 1 22.75 22.91A11.25 11.25 0 0 1 22.75 7.09Z"
private val SlideIn = CubicBezierEasing(0.5f, 0f, 0.1f, 1f)
private val SlideOut = CubicBezierEasing(0.4f, 0f, 0.1f, 1f)
private val Sway = CubicBezierEasing(0.45f, 0f, 0.55f, 1f)

/**
 * The link mark, alive. Left ring: this phone. Right ring: the PC. Moving to or
 * from [Mark.Linked] plays the join or part animation once. [from] is the state to
 * start in, for a screen that opens because the link just changed.
 */
@Composable
fun Rings(mark: Mark, width: Dp, label: String, modifier: Modifier = Modifier, from: Mark = mark) {
    val accent = LocalSkin.current.accent
    val lens = remember { PathParser().parsePathString(Lens).toPath() }
    val gap = remember { Animatable(if (from == Mark.Linked) 0f else GAP) }
    val solid = remember { Animatable(if (from == Mark.Linked) 1f else 0f) }
    val glow = remember { Animatable(0f) }
    val lean = remember { Animatable(0f) }
    val turn = remember { Animatable(0f) }

    val linked = mark == Mark.Linked
    LaunchedEffect(linked) {
        if (linked && solid.value < 1f) {
            launch { solid.animateTo(1f, tween(360)) }
            launch {
                gap.animateTo(-1.6f, tween(520, easing = SlideIn))
                gap.animateTo(0f, tween(240, easing = EaseInOut))
            }
            launch {
                delay(320)
                glow.animateTo(0.75f, tween(250))
                glow.animateTo(0f, tween(790))
            }
        } else if (!linked && solid.value > 0f) {
            glow.snapTo(0f)
            launch { solid.animateTo(0f, tween(440)) }
            launch { gap.animateTo(GAP, tween(520, easing = SlideOut)) }
        }
    }
    val waiting = mark == Mark.Waiting
    LaunchedEffect(waiting) {
        if (waiting) {
            launch { lean.animateTo(1f, infiniteRepeatable(tween(1200, easing = Sway), RepeatMode.Reverse)) }
            launch { turn.animateTo(turn.value + 360f, infiniteRepeatable(tween(9000, easing = LinearEasing))) }
        } else {
            launch { lean.animateTo(0f, tween(300)) }
        }
    }

    Canvas(modifier.size(width, width * (30f / 66f)).semantics { contentDescription = label }) {
        val k = size.width / 66f
        withTransform({ scale(k, k, Offset.Zero) }) {
            if (glow.value > 0f) drawPath(lens, accent, alpha = glow.value)
            val line = Stroke(3.5f)
            drawCircle(lerp(Ink, accent, solid.value), 13f, Offset(14.75f + 1.5f * lean.value, 15f), style = line)
            val pc = Offset(30.75f + gap.value - 4f * lean.value, 15f)
            if (solid.value < 1f) {
                // 10 dashes: the pattern closes exactly around the ring.
                val dashes = Stroke(3.5f, pathEffect = PathEffect.dashPathEffect(floatArrayOf(4.1f, 4.0681f)))
                withTransform({ rotate(turn.value, pc) }) {
                    drawCircle(Color(0xFFB8B8BF), 13f, pc, alpha = 1f - solid.value, style = dashes)
                }
            }
            if (solid.value > 0f) drawCircle(Ink, 13f, pc, alpha = solid.value, style = line)
        }
    }
}
