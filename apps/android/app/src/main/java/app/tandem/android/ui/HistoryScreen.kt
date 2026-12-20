package app.tandem.android.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.tandem.android.core.Core
import app.tandem.android.core.Thumbs
import java.text.DateFormat
import java.util.Calendar
import java.util.Date
import uniffi.tandem_ffi.EntryKind
import uniffi.tandem_ffi.HistoryEntry

fun ago(ms: ULong): String {
    val s = (System.currentTimeMillis() - ms.toLong()) / 1000
    return when {
        s < 50 -> "now"
        s < 3600 -> "${s / 60} min"
        s < 86400 -> "${s / 3600} h"
        else -> DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(ms.toLong()))
    }
}

/** "Today", "Yesterday" or the date. */
private fun day(ms: ULong): String {
    val then = Calendar.getInstance().apply { timeInMillis = ms.toLong() }
    fun same(o: Calendar) = then.get(Calendar.YEAR) == o.get(Calendar.YEAR) && then.get(Calendar.DAY_OF_YEAR) == o.get(Calendar.DAY_OF_YEAR)
    val now = Calendar.getInstance()
    if (same(now)) return "Today"
    now.add(Calendar.DAY_OF_YEAR, -1)
    if (same(now)) return "Yesterday"
    return DateFormat.getDateInstance(DateFormat.LONG).format(then.time)
}

fun openUri(ctx: Context, uri: String) {
    runCatching {
        ctx.startActivity(Intent(Intent.ACTION_VIEW).setData(Uri.parse(uri)).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
    }.onFailure { Core.say("No app can open this file") }
}

@Composable
fun HistoryRow(e: HistoryEntry, modifier: Modifier = Modifier, onDelete: (() -> Unit)? = null) {
    val ctx = LocalContext.current
    val failed = e.detail.startsWith("Failed")
    val copy: (() -> Unit)? = if (e.kind == EntryKind.CLIPBOARD && e.payload.isNotEmpty()) {
        {
            ctx.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("History", e.payload))
            Core.say("Copied")
        }
    } else {
        null
    }
    val open: (() -> Unit)? = if (e.kind == EntryKind.FILE && e.payload.startsWith("content://")) ({ openUri(ctx, e.payload) }) else null
    val lead = @Composable {
        when {
            e.hasThumb || (e.kind == EntryKind.FILE && Thumbs.isImage(e.title)) -> Lead(Ico.Image, Hue.Image)
            e.kind == EntryKind.FILE -> Lead(Ico.File, Hue.File)
            e.kind == EntryKind.CLIPBOARD -> Lead(Ico.Clip, Hue.Clip)
            else -> Lead(Ico.Bell, Hue.Alert)
        }
    }
    Item(
        e.title,
        if (failed) e.detail else "${if (e.incoming) "From" else "To"} ${e.peer} · ${ago(e.atMs)}",
        modifier,
        subColor = if (failed) Bad else LocalSkin.current.soft,
        lead = { if (e.hasThumb) Thumb(e.id, { Thumbs.history(e.id) }, lead) else lead() },
        onClick = copy ?: open,
        onLongClick = onDelete,
        longLabel = "Remove from history",
        trail = when {
            copy != null -> ({ IconBtn(Ico.Copy, "Copy again", copy) })
            open != null -> ({ IconBtn(Ico.Chevron, "Open", open) })
            else -> null
        },
    )
}

enum class Filter(val label: String, val kind: EntryKind?) {
    All("All", null),
    Images("Images", null),
    Files("Files", EntryKind.FILE),
    Clipboard("Clipboard", EntryKind.CLIPBOARD),
    Alerts("Alerts", EntryKind.NOTIFICATION),
}

@Composable
fun HistoryScreen() {
    val tick by Core.historyTick.collectAsStateWithLifecycle()
    var query by remember { mutableStateOf(TextFieldValue()) }
    var filter by remember { mutableStateOf(Filter.All) }
    var local by remember { mutableIntStateOf(0) }
    val items = remember(tick, query.text, filter, local) {
        Core.history(query.text, filter.kind).let { all -> if (filter == Filter.Images) all.filter { it.hasThumb } else all }
    }
    var confirmClear by remember { mutableStateOf(false) }
    var removing by remember { mutableStateOf<HistoryEntry?>(null) }

    HistoryView(items, query, filter, onQuery = { query = it }, onFilter = { filter = it }, onClear = { confirmClear = true }, onRemove = { removing = it })

    if (confirmClear) {
        Ask("Clear history?", "This removes the whole list on this phone. Received files stay where they are.", "Clear", { confirmClear = false }) {
            Core.node.value?.historyClear()
            local++
        }
    }
    removing?.let { e ->
        Ask("Remove from history?", e.title, "Remove", { removing = null }) {
            Core.node.value?.historyDelete(e.id)
            local++
        }
    }
}

@Composable
fun HistoryView(
    items: List<HistoryEntry>,
    query: TextFieldValue,
    filter: Filter,
    onQuery: (TextFieldValue) -> Unit,
    onFilter: (Filter) -> Unit,
    onClear: () -> Unit,
    onRemove: (HistoryEntry) -> Unit,
) {
    val soft = LocalSkin.current.soft
    val groups = remember(items) { items.groupBy { day(it.atMs) } }
    LazyColumn(Modifier.fillMaxSize().statusBarsPadding(), contentPadding = PaddingValues(bottom = 24.dp)) {
        item {
            Row(
                Modifier.fillMaxWidth().padding(start = 20.dp, end = 8.dp, top = 20.dp, bottom = 14.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Title("History")
                if (items.isNotEmpty()) TextBtn("Clear", onClear, color = soft)
            }
        }
        item { Field(query, onQuery, "Search", Ico.Search, Modifier.padding(horizontal = 20.dp)) }
        item {
            Row(
                Modifier.padding(top = 12.dp).horizontalScroll(rememberScrollState()).padding(horizontal = 20.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) { Filter.entries.forEach { f -> Chip(f.label, filter == f) { onFilter(f) } } }
        }
        if (items.isEmpty()) {
            item {
                Text(
                    if (query.text.isEmpty() && filter == Filter.All) "Nothing here yet." else "Nothing matches.",
                    Modifier.padding(horizontal = 20.dp, vertical = 28.dp),
                    color = soft,
                )
            }
        }
        groups.forEach { (day, list) ->
            item { Heading(day, Modifier.padding(horizontal = 20.dp)) }
            itemsIndexed(list, key = { _, e -> e.id }) { i, e ->
                HistoryRow(e, Modifier.padding(horizontal = 20.dp).panelSlice(i == 0, i == list.lastIndex)) { onRemove(e) }
            }
        }
        if (items.isNotEmpty()) {
            item { Small("Press and hold an item to remove it.", Modifier.padding(horizontal = 20.dp, vertical = 18.dp)) }
        }
    }
}

/** A yes-or-no question. */
@Composable
fun Ask(title: String, text: String, yes: String, close: () -> Unit, onYes: () -> Unit) {
    AlertDialog(
        onDismissRequest = close,
        title = { Text(title) },
        text = { Text(text) },
        confirmButton = {
            TextBtn(yes, {
                onYes()
                close()
            }, color = LocalSkin.current.accent)
        },
        dismissButton = { TextBtn("Cancel", close) },
    )
}
