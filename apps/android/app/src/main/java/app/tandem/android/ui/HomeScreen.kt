package app.tandem.android.ui

import android.Manifest
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.tandem.android.R
import app.tandem.android.core.Core
import app.tandem.android.core.DirectLink
import app.tandem.android.core.Thumbs
import app.tandem.android.core.Updates
import app.tandem.android.core.connected
import app.tandem.android.core.statusText
import app.tandem.android.service.LinkService
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tandem_ffi.EntryKind
import uniffi.tandem_ffi.HistoryEntry
import uniffi.tandem_ffi.Link
import uniffi.tandem_ffi.PeerInfo
import uniffi.tandem_ffi.Transfer
import uniffi.tandem_ffi.TransferStatus

fun size(n: ULong): String {
    val b = n.toDouble()
    return when {
        b >= 1 shl 30 -> "%.1f GB".format(b / (1 shl 30))
        b >= 1 shl 20 -> "%.1f MB".format(b / (1 shl 20))
        b >= 1 shl 10 -> "${(b / 1024).toInt()} KB"
        else -> "$n B"
    }
}

fun readClipboard(ctx: Context): Pair<String?, Uri?> {
    val cm = ctx.getSystemService(ClipboardManager::class.java)
    val item = cm.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0) ?: return null to null
    item.uri?.let { u -> if (ctx.contentResolver.getType(u)?.startsWith("image/") == true) return null to u }
    return item.coerceToText(ctx)?.toString()?.takeIf { it.isNotEmpty() } to null
}

suspend fun sendClipboardNow(ctx: Context): String {
    val (text, image) = readClipboard(ctx)
    return when {
        text != null -> Core.sendClipboardText(text)
        image != null -> {
            // The copied image may be gone, or its app may no longer let us read it.
            val bytes = withContext(Dispatchers.IO) {
                runCatching { ctx.contentResolver.openInputStream(image)?.use { it.readBytes() } }.getOrNull()
            } ?: return "That image is no longer available. Copy it again."
            if (bytes.size > 12 * 1024 * 1024) return "That image is too large for the clipboard — share it as a file instead"
            Core.sendClipboardImage(ctx.contentResolver.getType(image) ?: "image/png", bytes)
        }
        else -> "The clipboard is empty"
    }
}

/** What the rings show for a PC. */
fun PeerInfo?.mark(): Mark = when (this?.link) {
    Link.CONNECTED_LAN, Link.CONNECTED_INTERNET, Link.STANDBY -> Mark.Linked
    Link.CONNECTING -> Mark.Waiting
    else -> Mark.Apart
}

private val RUNNING = Regex("^(Sending|Receiving)")

@Composable
fun HomeScreen() {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val peers by Core.peers.collectAsStateWithLifecycle()
    val transfers by Core.transfers.collectAsStateWithLifecycle()
    val tick by Core.historyTick.collectAsStateWithLifecycle()
    val direct by DirectLink.state.collectAsStateWithLifecycle()
    val update by Updates.available.collectAsStateWithLifecycle()
    val pc = peers.firstOrNull { it.link.connected } ?: peers.lastOrNull()
    val active = transfers.values.filter { it.status == TransferStatus.ACTIVE }.reversed().take(6)
    val busy = active.map { it.name }.toSet()
    val recent = remember(tick, pc, busy) {
        // A running transfer has its own row, with a progress bar.
        Core.history("", null).filterNot { it.kind == EntryKind.FILE && it.title in busy && RUNNING.containsMatchIn(it.detail) }.take(8)
    }
    var resumed by remember { mutableIntStateOf(0) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { resumed++ }

    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) LinkService.sendUris(ctx, uris)
    }
    val nearby = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        if (ok) DirectLink.start() else Core.say("Needed to join your PC's direct Wi-Fi")
    }

    HomeView(
        pc = pc,
        active = active,
        recent = recent,
        noLocalNetwork = remember(resumed) { needsLocalNetwork(ctx) },
        update = update,
        directWifi = pc?.link?.connected == false && DirectLink.available(),
        direct = direct,
        onSendFiles = { pick.launch(arrayOf("*/*")) },
        onClipboard = { scope.launch { Core.say(sendClipboardNow(ctx)) } },
        onDirect = { nearby.launch(Manifest.permission.NEARBY_WIFI_DEVICES) },
        onStopDirect = { DirectLink.stop() },
        onRetry = { Core.connectSoon() },
        onAppSettings = { ctx.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${ctx.packageName}"))) },
    )
}

@Composable
fun HomeView(
    pc: PeerInfo?,
    active: List<Transfer>,
    recent: List<HistoryEntry>,
    noLocalNetwork: Boolean,
    update: Updates.Available?,
    directWifi: Boolean,
    direct: DirectLink.State,
    onSendFiles: () -> Unit,
    onClipboard: () -> Unit,
    onDirect: () -> Unit,
    onStopDirect: () -> Unit,
    onRetry: () -> Unit,
    onAppSettings: () -> Unit,
) {
    val ctx = LocalContext.current
    val appName = stringResource(R.string.app_name)
    val mark = pc.mark()
    val name = pc?.name ?: "Your PC"
    // While the PC's own Wi-Fi is being joined the card stays, so it can be stopped.
    val away = mark == Mark.Apart || (directWifi && direct != DirectLink.State.Off)

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).statusBarsPadding().padding(horizontal = 20.dp)) {
        Rings(
            mark, 104.dp,
            when (mark) {
                Mark.Linked -> "Phone and PC linked"
                Mark.Waiting -> "Looking for your PC"
                Mark.Apart -> "PC not reachable"
            },
            Modifier.padding(top = 34.dp),
        )
        Text(name, Modifier.padding(top = 16.dp).semantics { heading() }, fontSize = 34.sp, lineHeight = 40.sp, fontWeight = FontWeight.SemiBold)
        Text(
            if (mark == Mark.Waiting) "Looking for your PC" else pc?.statusText() ?: "",
            Modifier.padding(top = 4.dp, bottom = 26.dp),
            color = when (mark) {
                Mark.Linked -> Good
                Mark.Waiting -> LocalSkin.current.soft
                Mark.Apart -> Warn
            },
            fontSize = 15.sp,
        )

        if (noLocalNetwork) {
            Notice(
                "$appName can't reach your PC on Wi-Fi",
                "Android needs your OK first. Open the settings, tap Permissions, then allow “Nearby devices”.",
            ) { Btn("Open settings", onAppSettings, Modifier.weight(1f), primary = true) }
        }
        update?.let { u ->
            Notice("$appName ${u.version} is available", "Download it, then open the file to install. Your pairing and history stay.") {
                Btn("Download", { openUri(ctx, u.apkUrl) }, Modifier.weight(1.3f), Ico.Download, primary = true)
                Btn("Later", { Updates.dismiss() }, Modifier.weight(1f))
            }
        }
        AnimatedVisibility(away) {
            if (directWifi) {
                val (title, text) = when (direct) {
                    DirectLink.State.Asking -> "Joining $name's Wi-Fi…" to "Android may ask you to confirm."
                    DirectLink.State.Connected -> "On $name's own Wi-Fi" to "Linking over it now."
                    DirectLink.State.Failed -> "Couldn't join $name's Wi-Fi" to "Move closer to the PC and try again."
                    DirectLink.State.Off -> "No Wi-Fi around? Link directly" to
                        "Your phone joins $name's own Wi-Fi. No router or data needed. Android asks you to confirm."
                }
                Notice(title, text) {
                    if (direct == DirectLink.State.Asking || direct == DirectLink.State.Connected) {
                        Btn("Stop", onStopDirect, Modifier.weight(1f))
                    } else {
                        Btn("Link directly", onDirect, Modifier.weight(1.3f), Ico.Link, primary = true)
                        Btn("Retry", onRetry, Modifier.weight(1f), Ico.Refresh)
                    }
                }
            } else {
                Notice("$name isn't answering", "Make sure it's on, with $appName running.") {
                    Btn("Retry", onRetry, Modifier.weight(1f), Ico.Refresh)
                }
            }
        }

        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            // Files need both devices online; copied text waits for the PC.
            Btn("Send files", onSendFiles, Modifier.weight(1.15f), Ico.Send, primary = true, enabled = mark == Mark.Linked, height = 60.dp)
            Btn("Clipboard", onClipboard, Modifier.weight(1f), Ico.Clip, height = 60.dp)
        }
        Small(
            if (mark == Mark.Linked) "In any other app, use Share and pick $appName."
            else "Clipboard and notifications arrive once you're linked. Files need both devices online.",
            Modifier.padding(top = 12.dp),
        )

        Heading("Recent")
        Panel {
            active.forEachIndexed { i, t ->
                if (i > 0) Line()
                ActiveRow(t)
            }
            recent.forEachIndexed { i, e ->
                if (i > 0 || active.isNotEmpty()) Line()
                HistoryRow(e)
            }
            if (active.isEmpty() && recent.isEmpty()) {
                Item("Nothing yet", "Share a photo to “Send to PC”, or copy something on your PC.")
            }
        }
        Spacer(Modifier.height(24.dp))
    }
}

/** A card that explains something and offers buttons. */
@Composable
private fun Notice(title: String, text: String, buttons: @Composable RowScope.() -> Unit) {
    Panel(Modifier.padding(bottom = 14.dp)) {
        Column(Modifier.padding(18.dp)) {
            Text(title, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
            Text(text, Modifier.padding(top = 6.dp, bottom = 16.dp), color = LocalSkin.current.soft, fontSize = 15.sp, lineHeight = 20.sp)
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), content = buttons)
        }
    }
}

@Composable
private fun ActiveRow(t: Transfer) {
    val pct = if (t.size > 0u) (t.done.toDouble() / t.size.toDouble()).toFloat().coerceIn(0f, 1f) else 0f
    val image = Thumbs.isImage(t.name)
    Item(
        t.name,
        "${if (t.incoming) "Receiving" else "Sending"} · ${(pct * 100).toInt()}% of ${size(t.size)}",
        lead = { Lead(if (image) Ico.Image else Ico.File, if (image) Hue.Image else Hue.File) },
        extra = {
            Box(Modifier.padding(top = 8.dp).fillMaxWidth().height(4.dp).clip(CircleShape).background(Color.White.copy(alpha = 0.16f))) {
                Box(Modifier.fillMaxWidth(pct).fillMaxHeight().background(LocalSkin.current.accent, CircleShape))
            }
        },
    ) { IconBtn(Ico.X, "Cancel transfer") { Core.node.value?.cancelTransfer(t.id) } }
}
