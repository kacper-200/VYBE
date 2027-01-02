package pl.veltrona.vybe.ui

import android.text.format.DateFormat
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import pl.veltrona.vybe.PlayerState
import pl.veltrona.vybe.R
import pl.veltrona.vybe.Track
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale

private enum class Period(val days: Int?) { WEEK(7), MONTH(30), ALL(null) }

/** Midnight [back] days ago, local time. */
private fun midnight(back: Int): Date = Calendar.getInstance().apply {
    set(Calendar.HOUR_OF_DAY, 0); set(Calendar.MINUTE, 0); set(Calendar.SECOND, 0); set(Calendar.MILLISECOND, 0)
    add(Calendar.DAY_OF_YEAR, -back)
}.time

@Composable
fun StatsScreen(p: PlayerState, onPlay: PlayList, onAdd: (Track) -> Unit) {
    val c = colors
    val edit = rememberEdit()
    val context = LocalContext.current
    val topName = stringResource(R.string.top_tracks)
    var period by rememberSaveable { mutableStateOf(Period.WEEK) }
    var clearing by remember { mutableStateOf(false) }
    val chartDays = period.days ?: 30
    val stats = rememberLibrary(period) { lib ->
        lib.stats(period.days?.let { midnight(it - 1).time } ?: 0L, midnight(chartDays - 1).time)
    }
    LazyColumn(
        Modifier.fillMaxSize(), contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = 20.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        item {
            Segmented(
                listOf(
                    Period.WEEK to stringResource(R.string.days_7),
                    Period.MONTH to stringResource(R.string.days_30),
                    Period.ALL to stringResource(R.string.all_time),
                ),
                period,
            ) { period = it }
            Spacer(Modifier.height(10.dp))
        }
        if (stats == null) return@LazyColumn
        if (stats.plays == 0) {
            item { Empty(Icons.Chart, stringResource(R.string.no_stats), stringResource(R.string.no_stats_hint)) }
        } else {
            item {
                Tile(listened(stats.listenedMs), stringResource(R.string.listening_time), Modifier.fillMaxWidth(), big = true)
                Row(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Tile("${stats.plays}", stringResource(R.string.stat_plays), Modifier.weight(1f))
                    Tile("${stats.tracks}", stringResource(R.string.stat_tracks), Modifier.weight(1f))
                    Tile("${stats.artists}", stringResource(R.string.stat_artists), Modifier.weight(1f))
                }
                DayChart(stats.days, chartDays)
            }
            item { Heading(stringResource(R.string.top_tracks)) }
            itemsIndexed(stats.topTracks, key = { _, x -> x.track.id }) { i, x ->
                TrackRow(
                    x.track, x.track.id == p.track?.id, rank = i + 1, onPlay = { onPlay(topName, stats.topTracks.map { it.track }, i) },
                    sub = listOfNotNull(x.track.artist, playCount(x.plays)).joinToString(" · "),
                ) { IconAction(Icons.ListAdd, stringResource(R.string.add_to_playlist)) { onAdd(x.track) } }
            }
            if (stats.topArtists.isNotEmpty()) item { Heading(stringResource(R.string.top_artists)) }
            itemsIndexed(stats.topArtists, key = { _, a -> "artist:" + a.name }) { i, a ->
                Row(Modifier.fillMaxWidth().padding(8.dp, 6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Rank(i + 1)
                    Cover(a.coverTrackId, 42.dp, round = true)
                    Column(Modifier.padding(horizontal = 12.dp)) {
                        Text(a.name, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text("${listened(a.listenedMs)} · ${playCount(a.plays)}", color = c.muted, fontSize = 12.5.sp)
                    }
                }
            }
        }
        stats.firstPlay?.let { first ->
            item {
                Row(Modifier.fillMaxWidth().padding(top = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        stringResource(R.string.counting_since, DateFormat.getDateFormat(context).format(Date(first))),
                        Modifier.weight(1f), color = c.muted, fontSize = 12.5.sp,
                    )
                    TextButton({ clearing = true }) { Text(stringResource(R.string.reset)) }
                }
            }
        }
    }
    if (clearing) ConfirmDialog(
        stringResource(R.string.reset_title), stringResource(R.string.reset_text), stringResource(R.string.reset), { clearing = false },
    ) { edit { it.clearPlays() } }
}

@Composable
private fun Heading(text: String) =
    Text(text, Modifier.padding(start = 8.dp, top = 18.dp, bottom = 4.dp), fontWeight = FontWeight.Bold, color = colors.text2)

@Composable
private fun Tile(value: String, label: String, modifier: Modifier, big: Boolean = false) {
    val c = colors
    val shape = RoundedCornerShape(14.dp)
    Column(modifier.clip(shape).background(c.bg1).border(1.dp, c.line, shape).padding(14.dp, 12.dp)) {
        Text(value, fontSize = if (big) 28.sp else 20.sp, lineHeight = if (big) 34.sp else 26.sp, fontWeight = FontWeight.Bold, maxLines = 1)
        Text(label, color = c.muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** One bar per day; tap a bar to read it. */
@Composable
private fun DayChart(days: Map<String, Long>, count: Int) {
    val c = colors
    val locale = Locale.getDefault()
    val dates = remember(count) { List(count) { midnight(count - 1 - it) } }
    val key = remember { SimpleDateFormat("yyyy-MM-dd", Locale.ROOT) }
    val long = remember(locale) { SimpleDateFormat(DateFormat.getBestDateTimePattern(locale, "EEEEdMMMM"), locale) }
    val short = remember(locale, count) {
        SimpleDateFormat(if (count <= 7) "EEE" else DateFormat.getBestDateTimePattern(locale, "dMMM"), locale)
    }
    val values = dates.map { days[key.format(it)] ?: 0L }
    val max = values.max().coerceAtLeast(1)
    var picked by remember(count) { mutableIntStateOf(count - 1) }
    Column(Modifier.padding(top = 18.dp)) {
        Text(
            "${long.format(dates[picked])}: ${listened(values[picked])}", Modifier.padding(start = 2.dp, bottom = 10.dp), color = c.text2, fontSize = 13.sp,
        )
        Row(Modifier.fillMaxWidth().height(120.dp), horizontalArrangement = Arrangement.spacedBy(if (count <= 7) 8.dp else 2.dp)) {
            values.forEachIndexed { i, ms ->
                val tip = "${long.format(dates[i])}: ${listened(ms)}"
                Box(
                    Modifier.weight(1f).fillMaxHeight().clickable { picked = i }.semantics { contentDescription = tip },
                    contentAlignment = Alignment.BottomCenter,
                ) {
                    if (ms > 0) Box(
                        Modifier.fillMaxWidth().fillMaxHeight((ms.toFloat() / max).coerceAtLeast(.03f))
                            .background(if (i == picked) c.accent2 else c.accent, RoundedCornerShape(topStart = 4.dp, topEnd = 4.dp)),
                    )
                }
            }
        }
        Box(Modifier.fillMaxWidth().height(1.dp).background(c.line2))
        if (count <= 7) Row(Modifier.fillMaxWidth().padding(top = 5.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            dates.forEach { Text(short.format(it), Modifier.weight(1f), color = c.muted, fontSize = 11.sp, textAlign = TextAlign.Center, maxLines = 1) }
        } else Row(Modifier.fillMaxWidth().padding(top = 5.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(short.format(dates.first()), color = c.muted, fontSize = 11.sp)
            Text(short.format(dates.last()), color = c.muted, fontSize = 11.sp)
        }
    }
}
