package pl.veltrona.vybe.ui

import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.sp
import pl.veltrona.vybe.Accent
import pl.veltrona.vybe.Settings

/** Same tokens as VYBE on Windows. */
data class Colors(
    val bg: Color, val bg1: Color, val bg2: Color, val bg3: Color,
    val accent: Color, val accent2: Color,
) {
    val line = Color(0x0FFFFFFF)
    val line2 = Color(0x1AFFFFFF)
    val text = Color(0xFFEDEDF2)
    val text2 = Color(0xFFB4B4C0)
    val muted = Color(0xFF8C8C9A)
    val danger = Color(0xFFF2556B)
    val ok = Color(0xFF3DDC97)
    val warn = Color(0xFFF0B44C)
}

fun accentPair(a: Accent): Pair<Color, Color> = when (a) {
    Accent.VIOLET -> Color(0xFF8B5CF6) to Color(0xFFA98BFF)
    Accent.BLUE -> Color(0xFF3B82F6) to Color(0xFF7FB0FF)
    Accent.ROSE -> Color(0xFFF43F5E) to Color(0xFFFF8197)
    Accent.EMERALD -> Color(0xFF10B981) to Color(0xFF5CE0B4)
    Accent.AMBER -> Color(0xFFF59E0B) to Color(0xFFFFC560)
}

fun colorsFor(s: Settings): Colors {
    val (a, a2) = accentPair(s.accent)
    return if (s.oled) Colors(Color.Black, Color(0xFF08080A), Color(0xFF101014), Color(0xFF17171C), a, a2)
    else Colors(Color(0xFF0B0B0E), Color(0xFF111116), Color(0xFF17171E), Color(0xFF1E1E27), a, a2)
}

val LocalColors = staticCompositionLocalOf { colorsFor(Settings()) }
val colors: Colors @Composable get() = LocalColors.current

@Composable
fun VybeTheme(settings: Settings, content: @Composable () -> Unit) {
    val c = colorsFor(settings)
    MaterialTheme(
        colorScheme = darkColorScheme(
            primary = c.accent, onPrimary = Color.White, secondary = c.accent2, background = c.bg, surface = c.bg1,
            surfaceContainer = c.bg1, surfaceContainerHigh = c.bg2, surfaceContainerLow = c.bg1,
            onBackground = c.text, onSurface = c.text, onSurfaceVariant = c.text2, outline = c.line2, error = c.danger,
        ),
    ) {
        CompositionLocalProvider(
            LocalColors provides c,
            LocalContentColor provides c.text,
            LocalTextStyle provides TextStyle(fontSize = 14.sp, lineHeight = 20.sp),
            content = content,
        )
    }
}
