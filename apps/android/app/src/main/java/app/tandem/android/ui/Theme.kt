package app.tandem.android.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.size
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.shape.RoundedCornerShape

// One UI–flavoured Material 3: soft grey canvas, big rounded white cards,
// large titles, one blue accent. Same palette as the Windows app.
private val Light: ColorScheme = lightColorScheme(
    primary = Color(0xFF2F5BEA),
    onPrimary = Color.White,
    primaryContainer = Color(0xFFE1E8FF),
    onPrimaryContainer = Color(0xFF14307F),
    secondaryContainer = Color(0xFFE6E9F0),
    background = Color(0xFFF2F4F8),
    onBackground = Color(0xFF111318),
    surface = Color(0xFFF2F4F8),
    surfaceContainer = Color.White,
    surfaceContainerHigh = Color.White,
    surfaceContainerLow = Color.White,
    onSurface = Color(0xFF111318),
    onSurfaceVariant = Color(0xFF5B6270),
    outline = Color(0xFFD5D9E0),
    outlineVariant = Color(0xFFE3E6EB),
    error = Color(0xFFB3261E),
    tertiary = Color(0xFF157F3C),
)

private val Dark: ColorScheme = darkColorScheme(
    primary = Color(0xFF7A9BFF),
    onPrimary = Color(0xFF0B1A4A),
    primaryContainer = Color(0xFF26324F),
    onPrimaryContainer = Color(0xFFD9E2FF),
    secondaryContainer = Color(0xFF262B35),
    background = Color(0xFF0E1014),
    onBackground = Color(0xFFE8EAEE),
    surface = Color(0xFF0E1014),
    surfaceContainer = Color(0xFF171A21),
    surfaceContainerHigh = Color(0xFF1D2129),
    surfaceContainerLow = Color(0xFF171A21),
    onSurface = Color(0xFFE8EAEE),
    onSurfaceVariant = Color(0xFFA3AAB6),
    outline = Color(0xFF353B47),
    outlineVariant = Color(0xFF2A2F39),
    error = Color(0xFFFF8A80),
    tertiary = Color(0xFF5FD08A),
)

@Composable
fun TandemTheme(content: @Composable () -> Unit) {
    val base = Typography()
    MaterialTheme(
        colorScheme = if (isSystemInDarkTheme()) Dark else Light,
        typography = base.copy(
            headlineLarge = TextStyle(fontSize = 34.sp, fontWeight = FontWeight.Normal, lineHeight = 40.sp),
            titleLarge = base.titleLarge.copy(fontWeight = FontWeight.SemiBold),
            titleMedium = base.titleMedium.copy(fontWeight = FontWeight.SemiBold),
        ),
        shapes = Shapes(
            small = RoundedCornerShape(12.dp),
            medium = RoundedCornerShape(20.dp),
            large = RoundedCornerShape(26.dp),
        ),
    ) {
        // A Surface sets the default text/icon color to onBackground, so text
        // without an explicit color stays readable in both light and dark mode.
        Surface(color = MaterialTheme.colorScheme.background, contentColor = MaterialTheme.colorScheme.onBackground, content = content)
    }
}

/** Small line-icon set (same drawings as the Windows app). */
object Ico {
    private fun icon(name: String, vararg d: String): ImageVector {
        val b = ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f)
        d.forEach {
            b.addPath(
                pathData = addPathNodes(it),
                stroke = SolidColor(Color.Black),
                strokeLineWidth = 1.8f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            )
        }
        return b.build()
    }

    val Home = icon("home", "M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z")
    val History = icon("history", "M12 7v5l3 2M3.5 12a8.5 8.5 0 1 0 2.5-6M3 4v4h4")
    val Settings = icon("settings", "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z", "M19.4 12a7.4 7.4 0 0 0-.1-1.2l2-1.6-2-3.4-2.4 1a7.6 7.6 0 0 0-2-1.2L14.5 3h-4l-.4 2.6a7.6 7.6 0 0 0-2 1.2l-2.4-1-2 3.4 2 1.6a7.4 7.4 0 0 0 0 2.4l-2 1.6 2 3.4 2.4-1a7.6 7.6 0 0 0 2 1.2l.4 2.6h4l.4-2.6a7.6 7.6 0 0 0 2-1.2l2.4 1 2-3.4-2-1.6c.1-.4.1-.8.1-1.2z")
    val Touchpad = icon("touchpad", "M4 4h16v12H4zM4 16v4h8v-4M12 16v4h8v-4")
    val Pc = icon("pc", "M3 4h18v12H3zM8 20h8M12 16v4")
    val Download = icon("download", "M12 4v12m0 0-4.5-4.5M12 16l4.5-4.5M4 15v4a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-4")
    val Upload = icon("upload", "M12 16V4m0 0-4.5 4.5M12 4l4.5 4.5M4 15v4a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-4")
    val Clip = icon("clip", "M9 4h6v3H9z", "M7 5H6a1 1 0 0 0-1 1v14a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V6a1 1 0 0 0-1-1h-1")
    val File = icon("file", "M14 3H7a1 1 0 0 0-1 1v16a1 1 0 0 0 1 1h10a1 1 0 0 0 1-1V7zm0 0v4h4")
    val Bell = icon("bell", "M6 16V11a6 6 0 1 1 12 0v5l1.5 2h-15zM10 20a2 2 0 0 0 4 0")
    val X = icon("x", "M6 6l12 12M18 6 6 18")
    val Search = icon("search", "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zm9 2-4-4")
    val Check = icon("check", "M5 12.5 10 17 19 7")
    val Scan = icon("scan", "M4 8V5a1 1 0 0 1 1-1h3M16 4h3a1 1 0 0 1 1 1v3M20 16v3a1 1 0 0 1-1 1h-3M8 20H5a1 1 0 0 1-1-1v-3M7 12h10")
    val Trash = icon("trash", "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13")
    val Wifi = icon("wifi", "M2 9a15 15 0 0 1 20 0M5.5 12.5a10 10 0 0 1 13 0M9 16a5 5 0 0 1 6 0M12 19.5h.01")
    val Refresh = icon("refresh", "M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7")
    val Keyboard = icon("keyboard", "M3 6h18v12H3zM7 10h.01M11 10h.01M15 10h.01M7 14h10")
    val ArrowIn = icon("in", "M12 4v12m0 0-5-5m5 5 5-5M5 20h14")
    val ArrowOut = icon("out", "M12 20V8m0 0-5 5m5-5 5 5M5 4h14")
    val Back = icon("back", "M15 5l-7 7 7 7")
}

@Composable
fun Ic(v: ImageVector, size: Dp = 22.dp, tint: Color = LocalContentColor.current, modifier: Modifier = Modifier) =
    Icon(v, contentDescription = null, tint = tint, modifier = modifier.size(size))
