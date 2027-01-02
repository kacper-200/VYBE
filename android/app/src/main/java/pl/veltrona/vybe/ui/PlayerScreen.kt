package pl.veltrona.vybe.ui

import android.media.session.PlaybackState
import android.os.Build
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import pl.veltrona.vybe.Launcher
import pl.veltrona.vybe.PlayerState
import pl.veltrona.vybe.R
import pl.veltrona.vybe.Settings
import pl.veltrona.vybe.Source
import pl.veltrona.vybe.Track
import pl.veltrona.vybe.vybe

@Composable
fun sourceName(s: Source) = stringResource(
    when (s) {
        Source.YOUTUBE_MUSIC -> R.string.youtube_music
        Source.SPOTIFY -> R.string.spotify
        Source.ANY -> R.string.any_app
    },
)

@Composable
fun PlayerScreen(p: PlayerState, settings: Settings, allowed: Boolean, onAdd: (Track) -> Unit) {
    if (!allowed) {
        AccessCard()
        return
    }
    val c = colors
    val context = LocalContext.current
    val hub = context.vybe.hub
    val art = remember(p.art) { p.art?.asImageBitmap() }

    Box(Modifier.fillMaxSize()) {
        if (art != null && Build.VERSION.SDK_INT >= 31) {
            Image(
                art, null, Modifier.fillMaxWidth().fillMaxHeight(.7f).alpha(.32f).blur(70.dp), contentScale = ContentScale.Crop,
            )
            Box(Modifier.fillMaxWidth().fillMaxHeight(.72f).background(Brush.verticalGradient(listOf(Color.Transparent, c.bg))))
        }
        Column(
            Modifier.fillMaxSize().padding(horizontal = 24.dp, vertical = 12.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                val scale by animateFloatAsState(if (p.playing) 1f else .94f, label = "art")
                Crossfade(art, label = "cover") { bitmap ->
                    CoverImage(
                        bitmap,
                        Modifier.widthIn(max = 420.dp).aspectRatio(1f, matchHeightConstraintsFirst = false).scale(scale)
                            .shadow(28.dp, RoundedCornerShape(22.dp), spotColor = c.accent, ambientColor = c.accent),
                        RoundedCornerShape(22.dp),
                    )
                }
            }
            Row(Modifier.fillMaxWidth().padding(top = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(
                        p.track?.title ?: stringResource(if (p.ad) R.string.advertisement else R.string.nothing_playing),
                        fontSize = 23.sp, lineHeight = 28.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        p.track?.let { listOfNotNull(it.artist, it.album).joinToString(" · ") }
                            ?: if (p.ad) "" else stringResource(R.string.start_something, sourceName(settings.source)),
                        color = c.text2, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                }
                IconAction(
                    if (p.favorite) Icons.HeartFilled else Icons.Heart,
                    stringResource(if (p.favorite) R.string.remove_favorite else R.string.add_favorite),
                    enabled = p.track != null, tint = if (p.favorite) c.accent2 else c.text2, size = 28.dp,
                ) { p.track?.let { hub.setFavorite(it, !p.favorite) } }
            }
            SeekBar(p)
            Row(
                Modifier.fillMaxWidth().padding(top = 4.dp, bottom = 8.dp),
                horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically,
            ) {
                IconAction(Icons.ListAdd, stringResource(R.string.add_to_playlist), enabled = p.track != null, size = 25.dp) {
                    p.track?.let(onAdd)
                }
                IconAction(Icons.Previous, stringResource(R.string.previous), enabled = p.pkg != null, tint = c.text, size = 34.dp) { hub.previous() }
                val canStart = p.pkg != null || settings.source.pkg?.let { Launcher.installed(context, it) } == true
                val label = stringResource(if (p.playing) R.string.pause else R.string.play)
                Box(
                    Modifier.size(74.dp).shadow(18.dp, CircleShape, spotColor = c.accent, ambientColor = c.accent).clip(CircleShape)
                        .background(Brush.linearGradient(listOf(c.accent2, c.accent)))
                        .clickable(enabled = canStart, role = Role.Button) { hub.toggle() }
                        .semantics { contentDescription = label },
                    contentAlignment = Alignment.Center,
                ) { Icon(if (p.playing) Icons.Pause else Icons.Play, null, Modifier.size(34.dp), tint = Color.White) }
                IconAction(Icons.Next, stringResource(R.string.next), enabled = p.pkg != null, tint = c.text, size = 34.dp) { hub.next() }
                val app = p.pkg ?: settings.source.pkg
                IconAction(Icons.External, stringResource(R.string.open_app), enabled = app != null, size = 24.dp) {
                    app?.let { Launcher.openApp(context, it) }
                }
            }
            if (p.buttons.isNotEmpty()) Row(Modifier.padding(bottom = 4.dp), horizontalArrangement = Arrangement.spacedBy(18.dp)) {
                p.buttons.forEach { b ->
                    IconButton({ hub.press(b) }) {
                        if (b.icon != null) Icon(remember(b.icon) { b.icon.asImageBitmap() }, b.label, Modifier.size(24.dp), tint = c.text2)
                        else Text(b.label.take(1), color = c.text2)
                    }
                }
            }
            p.queue?.let { q ->
                Row(
                    Modifier.padding(bottom = 6.dp).clip(CircleShape).background(c.accent.copy(alpha = .16f)).padding(start = 14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        "${q.name}  ${q.index + 1}/${q.size}", Modifier.widthIn(max = 220.dp), color = c.accent2, fontSize = 13.sp,
                        fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                    IconAction(Icons.Close, stringResource(R.string.stop_queue), tint = c.accent2, size = 16.dp) { hub.stopQueue() }
                }
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                val (dot, text) = when {
                    !p.connected -> c.warn to stringResource(R.string.connecting)
                    p.pkg == null -> c.muted to stringResource(R.string.app_not_running, sourceName(settings.source))
                    else -> c.ok to (Source.entries.firstOrNull { it.pkg == p.pkg }?.let { sourceName(it) } ?: appLabel(p.pkg))
                }
                Box(Modifier.size(7.dp).background(dot, CircleShape))
                Text(text, color = c.muted, fontSize = 12.5.sp, maxLines = 1)
            }
        }
    }
}

@Composable
private fun appLabel(pkg: String): String {
    val pm = LocalContext.current.packageManager
    return remember(pkg) {
        runCatching { pm.getApplicationLabel(pm.getApplicationInfo(pkg, 0)).toString() }.getOrDefault(pkg)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SeekBar(p: PlayerState) {
    val c = colors
    val hub = LocalContext.current.vybe.hub
    val duration = p.track?.durationMs ?: 0L
    val latest by rememberUpdatedState(p)
    var position by remember(p.track?.id) { mutableLongStateOf(p.positionNow()) }
    var drag by remember(p.track?.id) { mutableStateOf<Float?>(null) }
    LaunchedEffect(p) {
        position = latest.positionNow()
        while (latest.playing) {
            delay(500)
            position = latest.positionNow()
        }
    }
    val seekable = duration > 0 && p.can(PlaybackState.ACTION_SEEK_TO)
    val fraction = drag ?: if (duration > 0) (position.toFloat() / duration).coerceIn(0f, 1f) else 0f
    val label = stringResource(R.string.seek)
    Column(Modifier.fillMaxWidth().padding(top = 8.dp)) {
        Slider(
            value = fraction, enabled = seekable,
            onValueChange = { drag = it },
            onValueChangeFinished = {
                drag?.let { position = (it * duration).toLong(); hub.seek(position) }
                drag = null
            },
            modifier = Modifier.height(32.dp).semantics { contentDescription = label },
            thumb = { if (seekable) Box(Modifier.size(15.dp).background(Color.White, CircleShape)) },
            track = {
                Box(Modifier.fillMaxWidth().height(5.dp).clip(CircleShape).background(c.text.copy(alpha = .14f))) {
                    Box(Modifier.fillMaxHeight().fillMaxWidth(fraction).background(Brush.horizontalGradient(listOf(c.accent, c.accent2))))
                }
            },
        )
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(clock((fraction * duration).toLong()), color = c.muted, fontSize = 12.sp)
            Text(if (duration > 0) clock(duration) else "–:––", color = c.muted, fontSize = 12.sp)
        }
    }
}

/** First run: why VYBE needs access, and how to give it. */
@Composable
private fun AccessCard() {
    val c = colors
    val context = LocalContext.current
    Column(
        Modifier.fillMaxSize().padding(24.dp), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Icon(Icons.Disc, null, Modifier.size(64.dp), tint = c.accent2)
        Text(
            stringResource(R.string.access_title), Modifier.padding(top = 20.dp), fontSize = 22.sp, lineHeight = 28.sp,
            fontWeight = FontWeight.Bold, textAlign = TextAlign.Center,
        )
        Text(stringResource(R.string.access_text), Modifier.padding(vertical = 12.dp), color = c.text2, textAlign = TextAlign.Center)
        Button({ Launcher.listenerSettings(context) }, Modifier.fillMaxWidth().heightIn(min = 50.dp)) { Text(stringResource(R.string.access_button)) }
        if (Build.VERSION.SDK_INT >= 33) {
            Text(
                stringResource(R.string.restricted_text), Modifier.padding(top = 24.dp, bottom = 4.dp), color = c.muted,
                fontSize = 13.sp, textAlign = TextAlign.Center,
            )
            TextButton({ Launcher.appInfo(context) }) { Text(stringResource(R.string.restricted_button)) }
        }
    }
}
