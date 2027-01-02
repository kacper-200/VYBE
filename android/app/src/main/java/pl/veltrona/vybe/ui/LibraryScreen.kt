package pl.veltrona.vybe.ui

import android.text.format.DateUtils
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import pl.veltrona.vybe.PlayerState
import pl.veltrona.vybe.Playlist
import pl.veltrona.vybe.R
import pl.veltrona.vybe.Track

/** (list name, tracks, start index) */
typealias PlayList = (String, List<Track>, Int) -> Unit

private enum class Tab { FAVORITES, PLAYLISTS, HISTORY }

@Composable
fun LibraryScreen(p: PlayerState, onPlay: PlayList, onAdd: (Track) -> Unit) {
    var tab by rememberSaveable { mutableStateOf(Tab.FAVORITES) }
    var openId by rememberSaveable { mutableStateOf<Long?>(null) }
    val playlists = rememberLibrary { it.playlists() }
    val open = playlists?.firstOrNull { it.id == openId }
    if (open != null) {
        BackHandler { openId = null }
        PlaylistView(open, p, onPlay) { openId = null }
        return
    }
    Column(Modifier.fillMaxSize().padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Segmented(
            listOf(
                Tab.FAVORITES to stringResource(R.string.favorites),
                Tab.PLAYLISTS to stringResource(R.string.playlists),
                Tab.HISTORY to stringResource(R.string.history),
            ),
            tab,
        ) { tab = it }
        when (tab) {
            Tab.FAVORITES -> Favorites(p, onPlay, onAdd)
            Tab.PLAYLISTS -> Playlists(playlists) { openId = it }
            Tab.HISTORY -> History(p, onPlay, onAdd)
        }
    }
}

@Composable
private fun Favorites(p: PlayerState, onPlay: PlayList, onAdd: (Track) -> Unit) {
    val edit = rememberEdit()
    val list = rememberLibrary { it.favorites() } ?: return
    val name = stringResource(R.string.favorites)
    if (list.isEmpty()) return Empty(Icons.Heart, stringResource(R.string.no_favorites), stringResource(R.string.no_favorites_hint))
    LazyColumn(contentPadding = PaddingValues(bottom = 16.dp)) {
        item { PlayBar(name, list, onPlay) }
        itemsIndexed(list, key = { _, t -> t.id }) { i, t ->
            TrackRow(t, t.id == p.track?.id, onPlay = { onPlay(name, list, i) }) {
                IconAction(Icons.ListAdd, stringResource(R.string.add_to_playlist)) { onAdd(t) }
                IconAction(Icons.HeartFilled, stringResource(R.string.remove_favorite), tint = colors.accent2) {
                    edit { it.setFavorite(t, false) }
                }
            }
        }
    }
}

/** Track count, shuffle and play for a whole list. */
@Composable
private fun PlayBar(name: String, list: List<Track>, onPlay: PlayList) {
    Row(Modifier.fillMaxWidth().padding(bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(trackCount(list.size), Modifier.weight(1f).padding(start = 8.dp), color = colors.muted, fontSize = 12.5.sp)
        IconAction(Icons.Shuffle, stringResource(R.string.shuffle), enabled = list.size > 1) { onPlay(name, list.shuffled(), 0) }
        Button({ onPlay(name, list, 0) }, enabled = list.isNotEmpty(), contentPadding = PaddingValues(start = 14.dp, end = 18.dp)) {
            Icon(Icons.Play, null, Modifier.size(17.dp))
            Text(stringResource(R.string.play), Modifier.padding(start = 6.dp))
        }
    }
}

@Composable
private fun Playlists(list: List<Playlist>?, onOpen: (Long) -> Unit) {
    val edit = rememberEdit()
    var naming by remember { mutableStateOf(false) }
    if (list == null) return
    LazyColumn(contentPadding = PaddingValues(bottom = 16.dp)) {
        item {
            TextButton({ naming = true }) {
                Icon(Icons.Plus, null, Modifier.size(18.dp))
                Text(stringResource(R.string.new_playlist), Modifier.padding(start = 8.dp))
            }
        }
        items(list, key = { it.id }) { pl ->
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).clickable { onOpen(pl.id) }.padding(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Cover(pl.coverTrackId, 58.dp)
                Column(Modifier.weight(1f).padding(horizontal = 14.dp)) {
                    Text(pl.name, fontWeight = FontWeight.SemiBold, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(trackCount(pl.count), color = colors.muted, fontSize = 12.5.sp)
                }
            }
        }
        if (list.isEmpty()) item { Empty(Icons.Library, stringResource(R.string.no_playlists)) }
    }
    if (naming) NameDialog(stringResource(R.string.new_playlist), confirm = stringResource(R.string.create), onDismiss = { naming = false }) { name ->
        edit { it.createPlaylist(name) }
        naming = false
    }
}

@Composable
private fun PlaylistView(pl: Playlist, p: PlayerState, onPlay: PlayList, onBack: () -> Unit) {
    val edit = rememberEdit()
    val entries = rememberLibrary(pl.id) { it.playlistEntries(pl.id) }
    var renaming by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().padding(horizontal = 16.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.Back, stringResource(R.string.back), onClick = onBack)
            Column(Modifier.weight(1f).padding(horizontal = 4.dp)) {
                Text(pl.name, fontSize = 19.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            IconAction(Icons.Edit, stringResource(R.string.rename), size = 20.dp) { renaming = true }
            IconAction(Icons.Trash, stringResource(R.string.delete), tint = colors.danger, size = 20.dp) { deleting = true }
        }
        if (entries?.isEmpty() == true) Empty(Icons.ListAdd, stringResource(R.string.empty_playlist), stringResource(R.string.empty_playlist_hint))
        val list = remember(entries) { entries.orEmpty().map { it.track } }
        LazyColumn(contentPadding = PaddingValues(top = 8.dp, bottom = 16.dp)) {
            if (list.isNotEmpty()) item { PlayBar(pl.name, list, onPlay) }
            itemsIndexed(entries.orEmpty(), key = { _, e -> e.id }) { i, e ->
                TrackRow(e.track, e.track.id == p.track?.id, onPlay = { onPlay(pl.name, list, i) }) {
                    IconAction(Icons.Close, stringResource(R.string.remove_from_playlist), size = 20.dp) { edit { it.removeEntry(e.id) } }
                }
            }
        }
    }
    if (renaming) NameDialog(stringResource(R.string.rename), pl.name, stringResource(R.string.save), { renaming = false }) { name ->
        edit { it.renamePlaylist(pl.id, name) }
        renaming = false
    }
    if (deleting) ConfirmDialog(
        stringResource(R.string.delete_playlist_title, pl.name), stringResource(R.string.cannot_undo), stringResource(R.string.delete),
        { deleting = false },
    ) {
        edit { it.deletePlaylist(pl.id) }
        onBack()
    }
}

@Composable
private fun History(p: PlayerState, onPlay: PlayList, onAdd: (Track) -> Unit) {
    val list = rememberLibrary { it.history() } ?: return
    if (list.isEmpty()) return Empty(Icons.Disc, stringResource(R.string.no_history))
    LazyColumn(contentPadding = PaddingValues(bottom = 16.dp)) {
        items(list, key = { it.id }) { h ->
            val ago = DateUtils.getRelativeTimeSpanString(h.at, System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS)
            TrackRow(
                h.track, h.track.id == p.track?.id, sub = listOfNotNull(h.track.artist, ago).joinToString(" · "), onPlay = { onPlay("", listOf(h.track), 0) },
            ) { IconAction(Icons.ListAdd, stringResource(R.string.add_to_playlist)) { onAdd(h.track) } }
        }
    }
}
