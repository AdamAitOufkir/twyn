package app.tandem.android.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.scale
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The themes in Settings. Same names and look as the Windows app. */
enum class AppTheme(val id: String, val label: String) {
    Dark("dark", "Dark"),
    Wallpaper("wallpaper", "Wallpaper"),
    Dusk("dusk", "Dusk"),
    Coast("coast", "Coast"),
    Plain("plain", "Plain"),
    ;

    companion object {
        fun of(id: String?) = entries.firstOrNull { it.id == id } ?: Dark
    }
}

/** The phone's own wallpaper and what was measured from it. */
@Immutable
class Wall(val image: ImageBitmap, val bright: Float, val accent: Color)

// Text is always light on a dark window; dark text goes on the accent.
val Ink = Color(0xFFF3F3F5)
val OnAccent = Color(0xFF0E1622)
val Good = Color(0xFFA6DDB8)
val Warn = Color(0xFFF2C661)
val Bad = Color(0xFFFF9A8F)
private val Sky = Color(0xFF78AEF5)

/** What kind of thing a row is about. Only the vivid themes color it. */
enum class Hue(val color: Color) { Image(Color(0xFFF4AE84)), File(Sky), Clip(Color(0xFF74D6C4)), Alert(Warn) }

/**
 * The colors of one theme. Over a picture, the picture is blurred and dimmed, and
 * dimmed more the brighter it is, so light text stays readable even on white.
 */
@Immutable
class Skin(
    val picture: ImageBitmap?,
    private val vivid: Boolean,
    val accent: Color,
    bright: Float,
    glass: Color,
    muted: Boolean = false,
) {
    private val g = picture != null
    val scrim = if (muted) 0.51f else 0.26f + bright * (if (vivid) 0.40f else 0.42f)
    val lift = if (muted) 0.51f else (if (vivid) 0.80f - bright * 0.15f else 0.72f - bright * 0.24f)
    val saturation = if (vivid) 1.3f else 0.75f
    val blur = if (vivid) 14.dp else 18.dp

    val base = if (g) Color(0xFF141416) else Color(0xFF1A1A1D)
    val card = if (g) glass.copy(alpha = (if (vivid) 0.50f else 0.42f) + bright * 0.12f) else Color(0xFF26262A)
    val border = Color.White.copy(alpha = if (g) 0.12f else 0.07f)
    val line = Color.White.copy(alpha = if (g) 0.10f else 0.07f)
    val control = if (g) Color.White.copy(alpha = 0.12f) else Color(0xFF333338)
    val field = Color.Black.copy(alpha = 0.32f)
    val bar = if (g) Color(0x8C0C0B10) else Color(0xFF202024)
    val soft = if (g) Color(0xFFD6D6DC) else Color(0xFFBDBDC4)

    fun hue(h: Hue) = if (vivid) h.color else accent

    companion object {
        fun of(theme: AppTheme, wall: Wall?): Skin = when (theme) {
            AppTheme.Dusk -> Skin(Art.dusk, true, Color(0xFFF4AE84), 0.45f, Color(40, 20, 34))
            AppTheme.Coast -> Skin(Art.coast, true, Color(0xFF74D6C4), 0.42f, Color(6, 30, 34))
            AppTheme.Plain -> Skin(null, false, Sky, 0f, Color.Black)
            // Until the wallpaper can be read, this theme looks like Dark.
            AppTheme.Wallpaper if wall != null -> Skin(wall.image, false, wall.accent, wall.bright, Color(18, 18, 22))
            else -> Skin(Art.dusk, false, Sky, 0.45f, Color(18, 18, 22), muted = true)
        }
    }
}

val LocalSkin = staticCompositionLocalOf<Skin> { error("no theme") }

@Composable
fun TandemTheme(theme: AppTheme, wall: Wall?, content: @Composable () -> Unit) {
    val skin = remember(theme, wall) { Skin.of(theme, wall) }
    // Material's own parts (dialogs, snackbars, ripples) follow the same colors.
    val scheme = darkColorScheme(
        primary = skin.accent,
        onPrimary = OnAccent,
        secondaryContainer = Color(0xFF33333A),
        background = skin.base,
        onBackground = Ink,
        surface = skin.base,
        onSurface = Ink,
        onSurfaceVariant = skin.soft,
        surfaceContainer = Color(0xFF242428),
        surfaceContainerHigh = Color(0xFF242428),
        surfaceContainerHighest = Color(0xFF33333A),
        inverseSurface = Color(0xFF33333A),
        inverseOnSurface = Ink,
        outline = Color(0xFFB8B8BF),
        error = Bad,
    )
    MaterialTheme(
        colorScheme = scheme,
        shapes = Shapes(small = RoundedCornerShape(12.dp), medium = RoundedCornerShape(16.dp), large = RoundedCornerShape(20.dp)),
    ) {
        CompositionLocalProvider(
            LocalSkin provides skin,
            LocalContentColor provides Ink,
            LocalTextStyle provides TextStyle(fontSize = 16.sp, lineHeight = 22.sp),
        ) {
            Box(Modifier.fillMaxSize().background(skin.base)) {
                skin.picture?.let { Backdrop(it, skin) }
                content()
            }
        }
    }
}

/** The blurred, dimmed picture behind every screen. It never moves, so it is drawn once. */
@Composable
private fun Backdrop(picture: ImageBitmap, skin: Skin) {
    Box(Modifier.fillMaxSize().clipToBounds()) {
        Image(
            picture,
            contentDescription = null,
            contentScale = ContentScale.Crop,
            colorFilter = remember(skin) { tone(skin.saturation, skin.lift) },
            // Slightly larger than the screen: the blur fades out at the picture's edges.
            modifier = Modifier.fillMaxSize().scale(1.14f).blur(skin.blur),
        )
        Box(Modifier.fillMaxSize().background(Color(14, 12, 18).copy(alpha = skin.scrim)))
    }
}

/** Saturation, then brightness. */
fun tone(saturation: Float, lift: Float): ColorFilter {
    val m = ColorMatrix().apply { setToSaturation(saturation) }
    for (row in 0..2) for (col in 0..2) m[row, col] *= lift
    return ColorFilter.colorMatrix(m)
}

/** The two built-in pictures, drawn (not photos), the same as in the Windows app. */
object Art {
    val dusk: ImageBitmap by lazy {
        draw(
            listOf(0f to 0xFF1E2A55, 0.45f to 0xFF7A4E6E, 0.75f to 0xFFE08A62, 1f to 0xFFF6C08A),
            Offset(640f, 420f), 92f, 0xFFFFD7A3,
            "M0 470L120 380L230 440L360 330L480 430L600 360L720 450L850 350L1000 430V680H0Z" to 0xFF5A3F63,
            "M0 540L150 450L300 520L430 430L560 530L700 460L860 540L1000 480V680H0Z" to 0xFF35284A,
            "M0 600L200 540L380 610L560 560L760 620L1000 570V680H0Z" to 0xFF1C1830,
        )
    }
    val coast: ImageBitmap by lazy {
        draw(
            listOf(0f to 0xFF0B2433, 0.55f to 0xFF1F6F78, 1f to 0xFF9AD8C8),
            Offset(690f, 110f), 44f, 0xFFEAF6F2,
            "M0 430C160 380 300 460 470 410S800 360 1000 420V680H0Z" to 0xFF2B8A82,
            "M0 500C200 450 360 540 560 490S860 450 1000 500V680H0Z" to 0xFF17545A,
            "M0 580C220 540 420 610 640 570S900 550 1000 590V680H0Z" to 0xFF0B3036,
        )
    }

    /** The drawing is 1000 x 680; phones show a tall slice of it around the sun. */
    private fun draw(sky: List<Pair<Float, Long>>, sun: Offset, r: Float, sunColor: Long, vararg hills: Pair<String, Long>): ImageBitmap {
        val w = 320
        val h = 680
        val out = ImageBitmap(w, h)
        CanvasDrawScope().draw(Density(1f), LayoutDirection.Ltr, Canvas(out), Size(w.toFloat(), h.toFloat())) {
            withTransform({ translate(-480f, 0f) }) {
                drawRect(
                    Brush.verticalGradient(*sky.map { it.first to Color(it.second) }.toTypedArray(), startY = 0f, endY = 680f),
                    size = Size(1000f, 680f),
                )
                drawCircle(Color(sunColor), r, sun)
                hills.forEach { (d, c) -> drawPath(PathParser().parsePathString(d).toPath(), Color(c)) }
            }
        }
        return out
    }
}
