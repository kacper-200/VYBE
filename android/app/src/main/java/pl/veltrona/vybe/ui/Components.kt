package pl.veltrona.vybe.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import pl.veltrona.vybe.Library
import pl.veltrona.vybe.R
import pl.veltrona.vybe.Track
import pl.veltrona.vybe.vybe
import java.util.Locale

/** Loads from the library and reloads whenever it changes. */
@Composable
fun <T> rememberLibrary(vararg keys: Any?, load: (Library) -> T): T? {
    val app = LocalContext.current.vybe
    val version by app.library.version.collectAsStateWithLifecycle()
    val value = remember(*keys) { mutableStateOf<T?>(null) }
    LaunchedEffect(version, *keys) { value.value = withContext(Dispatchers.IO) { load(app.library) } }
    return value.value
}

/** Runs a library change in the background, in order with the statistics. */
@Composable
fun rememberEdit(): ((Library) -> Unit) -> Unit {
    val app = LocalContext.current.vybe
    val scope = rememberCoroutineScope()
    val io = remember { app.hub.io.asCoroutineDispatcher() }
    return { change -> scope.launch(io) { change(app.library) } }
}

@Composable
fun Cover(trackId: String?, size: Dp, modifier: Modifier = Modifier, round: Boolean = false) {
    val covers = LocalContext.current.vybe.covers
    val version by covers.version.collectAsStateWithLifecycle()
    val bitmap by produceState(trackId?.let { covers.cached(it)?.asImageBitmap() }, trackId, version) {
        value = if (trackId == null) null else withContext(Dispatchers.IO) { covers.load(trackId)?.asImageBitmap() }
    }
    CoverImage(bitmap, modifier.size(size), if (round) CircleShape else RoundedCornerShape(8.dp))
}

@Composable
fun CoverImage(bitmap: ImageBitmap?, modifier: Modifier, shape: androidx.compose.ui.graphics.Shape) {
    val c = colors
    Box(
        modifier.clip(shape).background(c.bg2)
            .background(Brush.radialGradient(listOf(c.accent.copy(alpha = .22f), Color.Transparent))),
        contentAlignment = Alignment.Center,
    ) {
        if (bitmap != null) Image(bitmap, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        else Icon(Icons.Disc, null, Modifier.fillMaxSize(.42f), tint = c.accent.copy(alpha = .7f))
    }
}

@Composable
fun IconAction(icon: ImageVector, label: String, enabled: Boolean = true, tint: Color = colors.text2, size: Dp = 22.dp, onClick: () -> Unit) {
    IconButton(onClick, enabled = enabled) {
        Icon(icon, label, Modifier.size(size), tint = if (enabled) tint else tint.copy(alpha = .35f))
    }
}

@Composable
fun TrackRow(
    track: Track,
    active: Boolean,
    sub: String? = null,
    rank: Int? = null,
    onPlay: () -> Unit,
    actions: @Composable RowScope.() -> Unit = {},
) {
    val c = colors
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp))
            .clickable(onClickLabel = stringResource(R.string.play), onClick = onPlay)
            .padding(start = 8.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (rank != null) Rank(rank)
        Cover(track.id, 46.dp)
        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
            Text(
                track.title, maxLines = 1, overflow = TextOverflow.Ellipsis, fontWeight = FontWeight.SemiBold,
                color = if (active) c.accent2 else c.text,
            )
            Text(
                sub ?: track.artist ?: stringResource(R.string.unknown_artist), maxLines = 1,
                overflow = TextOverflow.Ellipsis, color = c.muted, fontSize = 12.5.sp,
            )
        }
        actions()
    }
}

@Composable
fun Rank(n: Int) = Text(
    "$n", Modifier.width(24.dp).padding(end = 8.dp), color = colors.muted, fontSize = 12.sp,
    fontWeight = FontWeight.SemiBold, textAlign = TextAlign.End, maxLines = 1, softWrap = false,
)

@Composable
fun <T> Segmented(options: List<Pair<T, String>>, value: T, onChange: (T) -> Unit) {
    val c = colors
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(c.bg2)
            .border(1.dp, c.line, RoundedCornerShape(12.dp)).padding(3.dp).selectableGroup(),
    ) {
        options.forEach { (v, label) ->
            val on = v == value
            Box(
                Modifier.weight(1f).heightIn(min = 42.dp).clip(RoundedCornerShape(9.dp))
                    .background(if (on) c.bg3 else Color.Transparent)
                    .selectable(on, role = Role.RadioButton) { onChange(v) }
                    .padding(horizontal = 4.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    label, color = if (on) c.text else c.muted, fontWeight = FontWeight.SemiBold, fontSize = 12.5.sp,
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
fun Card(title: String? = null, content: @Composable ColumnScope.() -> Unit) {
    val c = colors
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(c.bg1)
            .border(1.dp, c.line, RoundedCornerShape(16.dp)).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (title != null) Text(title, fontWeight = FontWeight.Bold)
        content()
    }
}

@Composable
fun Empty(icon: ImageVector, title: String, hint: String? = null) {
    val c = colors
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 56.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Icon(icon, null, Modifier.size(34.dp), tint = c.accent2.copy(alpha = .8f))
        Text(title, color = c.text2, textAlign = TextAlign.Center)
        if (hint != null) Text(hint, color = c.muted, fontSize = 12.5.sp, textAlign = TextAlign.Center)
    }
}

/** Ask for a playlist name. */
@Composable
fun NameDialog(title: String, initial: String = "", confirm: String, onDismiss: () -> Unit, onDone: (String) -> Unit) {
    var name by remember { mutableStateOf(initial) }
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = colors.bg2,
        title = { Text(title, fontWeight = FontWeight.Bold) },
        text = {
            OutlinedTextField(
                name, { name = it.take(80) }, singleLine = true, modifier = Modifier.fillMaxWidth(),
                label = { Text(stringResource(R.string.playlist_name)) },
            )
        },
        confirmButton = { TextButton({ onDone(name) }, enabled = name.isNotBlank()) { Text(confirm) } },
        dismissButton = { TextButton(onDismiss) { Text(stringResource(R.string.cancel)) } },
    )
}

@Composable
fun ConfirmDialog(title: String, text: String, confirm: String, onDismiss: () -> Unit, onConfirm: () -> Unit) = AlertDialog(
    onDismissRequest = onDismiss,
    containerColor = colors.bg2,
    title = { Text(title, fontWeight = FontWeight.Bold) },
    text = { Text(text, color = colors.text2) },
    confirmButton = { TextButton({ onConfirm(); onDismiss() }) { Text(confirm, color = colors.danger) } },
    dismissButton = { TextButton(onDismiss) { Text(stringResource(R.string.cancel)) } },
)

/** Bottom sheet: pick a playlist for [track], or make a new one. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AddToPlaylistSheet(track: Track, onDismiss: () -> Unit, onAdded: (String) -> Unit) {
    val c = colors
    val edit = rememberEdit()
    var naming by remember { mutableStateOf(false) }
    val lists = rememberLibrary { it.playlists() }.orEmpty()
    val add = { id: Long, name: String ->
        edit { it.addToPlaylist(id, track) }
        onAdded(name)
        onDismiss()
    }
    ModalBottomSheet(onDismiss, containerColor = c.bg1) {
        Text(
            stringResource(R.string.add_to_playlist), Modifier.padding(horizontal = 20.dp, vertical = 4.dp),
            fontWeight = FontWeight.Bold, fontSize = 17.sp,
        )
        LazyColumn(Modifier.padding(horizontal = 12.dp).padding(bottom = 20.dp)) {
            items(lists, key = { it.id }) { p ->
                Row(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).clickable { add(p.id, p.name) }.padding(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Cover(p.coverTrackId, 42.dp)
                    Text(p.name, Modifier.weight(1f).padding(horizontal = 12.dp), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text("${p.count}", color = c.muted)
                }
            }
            item {
                TextButton({ naming = true }, Modifier.padding(top = 4.dp)) {
                    Icon(Icons.Plus, null, Modifier.size(18.dp))
                    Text(stringResource(R.string.new_playlist), Modifier.padding(start = 8.dp))
                }
            }
        }
    }
    if (naming) NameDialog(stringResource(R.string.new_playlist), confirm = stringResource(R.string.create), onDismiss = { naming = false }) { name ->
        edit { lib -> lib.createPlaylist(name)?.let { lib.addToPlaylist(it, track) } }
        onAdded(name.trim())
        onDismiss()
    }
}

fun clock(ms: Long): String {
    val s = ms.coerceAtLeast(0) / 1000
    return if (s >= 3600) String.format(Locale.ROOT, "%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60)
    else String.format(Locale.ROOT, "%d:%02d", s / 60, s % 60)
}

@Composable
fun listened(ms: Long): String {
    val min = (ms / 60_000).toInt()
    return if (min < 60) stringResource(R.string.minutes, min) else stringResource(R.string.hours_minutes, min / 60, min % 60)
}

@Composable
fun trackCount(n: Int) = pluralStringResource(R.plurals.tracks, n, n)

@Composable
fun playCount(n: Int) = pluralStringResource(R.plurals.plays, n, n)
