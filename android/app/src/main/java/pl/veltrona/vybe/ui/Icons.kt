package pl.veltrona.vybe.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

/** The icon set of VYBE on Windows (24 px grid, rounded strokes). */
object Icons {
    private fun icon(name: String, stroke: String = "", fill: String = ""): ImageVector =
        ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).apply {
            if (fill.isNotEmpty()) addPath(addPathNodes(fill), fill = SolidColor(Color.White))
            if (stroke.isNotEmpty()) addPath(
                addPathNodes(stroke), stroke = SolidColor(Color.White), strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round,
            )
        }.build()

    private fun circle(x: Float, y: Float, r: Float) = "M${x - r} ${y}a$r $r 0 1 0 ${2 * r} 0a$r $r 0 1 0 ${-2 * r} 0Z"

    private const val HEART = "M12 20s-7.5-4.6-7.5-10.1A4.4 4.4 0 0 1 12 7.3a4.4 4.4 0 0 1 7.5 2.6C19.5 15.4 12 20 12 20Z"
    private const val NEXT = "M5 5.6v12.8a.9.9 0 0 0 1.4.75l9.3-6.4a.9.9 0 0 0 0-1.5L6.4 4.85A.9.9 0 0 0 5 5.6ZM17 5.6h2.6v12.8H17Z"
    private const val PREVIOUS = "M19 5.6v12.8a.9.9 0 0 1-1.4.75l-9.3-6.4a.9.9 0 0 1 0-1.5l9.3-6.4A.9.9 0 0 1 19 5.6ZM4.4 5.6H7v12.8H4.4Z"

    val Play = icon("play", fill = "M7 4.8v14.4a1 1 0 0 0 1.52.85l11.5-7.2a1 1 0 0 0 0-1.7L8.52 3.95A1 1 0 0 0 7 4.8Z")
    val Pause = icon("pause", fill = "M6.5 4.5h3v15h-3ZM14.5 4.5h3v15h-3Z", stroke = "M7 5h2v14H7ZM15 5h2v14h-2Z")
    val Next = icon("next", fill = NEXT)
    val Previous = icon("previous", fill = PREVIOUS)
    val Heart = icon("heart", stroke = HEART)
    val HeartFilled = icon("heart-filled", stroke = HEART, fill = HEART)
    val Disc = icon("disc", stroke = circle(12f, 12f, 8.5f) + circle(12f, 12f, 2.4f))
    val Library = icon("library", stroke = "M4 4.5v15M8.5 4.5v15M13 5.2l3.6-.9 3.4 14.6-3.6.9Z")
    val Settings = icon("settings", stroke = "M4 7h10M18 7h2M4 17h2M10 17h10" + circle(16f, 7f, 2.2f) + circle(8f, 17f, 2.2f))
    val Chart = icon("chart", stroke = "M4 20h16M6.5 16v-4M12 16V6M17.5 16v-7")
    val Plus = icon("plus", stroke = "M12 5.5v13M5.5 12h13")
    val Trash = icon("trash", stroke = "M5 7h14M10 7V5h4v2M7 7l.8 12h8.4L17 7")
    val Edit = icon("edit", stroke = "M14.5 5.5l4 4L9 19H5v-4Z")
    val Back = icon("back", stroke = "M14.5 6l-6 6 6 6")
    val External = icon("external", stroke = "M14 5h5v5M19 5l-8 8M17 14v4a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V8a1 1 0 0 1 1-1h4")
    val ListAdd = icon("list-add", stroke = "M4 6.5h11M4 11.5h11M4 16.5h7M17 14v6M14 17h6")
    val Shuffle = icon("shuffle", stroke = "M4 7h3.2c1.5 0 2.8.8 3.6 2l2.4 4.2c.8 1.2 2.1 2 3.6 2H20M4 17h3.2c1.5 0 2.8-.8 3.6-2M13.2 10.6l.2-.4c.8-1.9 2.1-3.2 3.6-3.2H20M17.5 4.5L20 7l-2.500 2.500M17.500 12.700L20 15.200l-2.500 2.500")
    val Close = icon("close", stroke = "M7 7l10 10M17 7L7 17")
}
