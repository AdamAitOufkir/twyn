package app.tandem.android.ui

import android.Manifest
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.tandem.android.R
import app.tandem.android.core.Core
import app.tandem.android.core.DirectLink
import app.tandem.android.core.ReceivedFilesImpl
import app.tandem.android.core.Thumbs
import app.tandem.android.core.Updates
import app.tandem.android.core.connected
import app.tandem.android.core.statusText
import app.tandem.android.core.userMessage
import app.tandem.android.service.LinkService
import app.tandem.android.service.NotifListener
import app.tandem.android.service.ScreenshotWatcher
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tandem_ffi.EntryKind
import uniffi.tandem_ffi.HistoryEntry
import uniffi.tandem_ffi.Link
import uniffi.tandem_ffi.TandemException
import uniffi.tandem_ffi.Transfer
import uniffi.tandem_ffi.TransferStatus

// ---- building blocks -----------------------------------------------------------

@Composable
fun Centered(text: String) {
    Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background), contentAlignment = Alignment.Center) {
        Text(text, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(32.dp))
    }
}

/** One UI style: big title with lots of air above it. */
@Composable
fun BigTitle(title: String, subtitle: String? = null) {
    Column(Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, top = 56.dp, bottom = 20.dp)) {
        Text(title, style = MaterialTheme.typography.headlineLarge, color = MaterialTheme.colorScheme.onBackground)
        if (subtitle != null) {
            Spacer(Modifier.height(6.dp))
            Text(subtitle, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

@Composable
fun Section(title: String? = null, content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.padding(horizontal = 16.dp, vertical = 6.dp)) {
        if (title != null) {
            Text(
                title,
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(start = 12.dp, bottom = 8.dp, top = 8.dp),
            )
        }
        Card(
            shape = MaterialTheme.shapes.large,
            colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
            modifier = Modifier.fillMaxWidth(),
        ) { Column(content = content) }
    }
}

@Composable
fun Row2(
    title: String,
    subtitle: String? = null,
    icon: ImageVector? = null,
    onClick: (() -> Unit)? = null,
    trailing: @Composable (() -> Unit)? = null,
    leading: @Composable (() -> Unit)? = null,
) {
    Row(
        Modifier.fillMaxWidth().then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(horizontal = 20.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (leading != null) {
            leading()
            Spacer(Modifier.width(14.dp))
        } else if (icon != null) {
            Box(
                Modifier.size(38.dp).clip(CircleShape).background(MaterialTheme.colorScheme.primaryContainer),
                contentAlignment = Alignment.Center,
            ) { Ic(icon, 20.dp, MaterialTheme.colorScheme.primary) }
            Spacer(Modifier.width(14.dp))
        }
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (subtitle != null) {
                Text(subtitle, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        if (trailing != null) {
            Spacer(Modifier.width(12.dp))
            trailing()
        }
    }
}

@Composable
private fun Divider() = HorizontalDivider(Modifier.padding(start = 20.dp), color = MaterialTheme.colorScheme.outlineVariant)

/** An image preview, loaded off the main thread. Shows `fallback` until it's ready or if there is none. */
@Composable
fun Thumb(key: Any, size: Dp, load: () -> ImageBitmap?, fallback: @Composable () -> Unit) {
    val img by produceState<ImageBitmap?>(null, key) { value = withContext(Dispatchers.IO) { runCatching(load).getOrNull() } }
    val bmp = img
    if (bmp == null) {
        fallback()
    } else {
        Image(bmp, null, contentScale = ContentScale.Crop, modifier = Modifier.size(size).clip(RoundedCornerShape(10.dp)))
    }
}

fun size(n: ULong): String {
    val b = n.toDouble()
    return when {
        b >= 1 shl 30 -> "%.1f GB".format(b / (1 shl 30))
        b >= 1 shl 20 -> "%.1f MB".format(b / (1 shl 20))
        b >= 1 shl 10 -> "${(b / 1024).toInt()} KB"
        else -> "${n} B"
    }
}

fun ago(ms: ULong): String {
    val s = (System.currentTimeMillis() - ms.toLong()) / 1000
    return when {
        s < 50 -> "now"
        s < 3600 -> "${s / 60} min"
        s < 86400 -> "${s / 3600} h"
        else -> DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(ms.toLong()))
    }
}

// ---- pairing --------------------------------------------------------------------

@Composable
fun PairScreen() {
    val ctx = LocalContext.current
    val appName = stringResource(R.string.app_name)
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var manual by remember { mutableStateOf(false) }
    var code by remember { mutableStateOf("") }

    fun pairWith(qr: String) {
        busy = true
        error = null
        scope.launch {
            try {
                Core.pair(qr)
            } catch (e: TandemException) {
                error = e.userMessage
            } catch (e: Exception) {
                error = e.userMessage
            } finally {
                busy = false
            }
        }
    }

    fun startScan() {
        val opts = GmsBarcodeScannerOptions.Builder().setBarcodeFormats(Barcode.FORMAT_QR_CODE).build()
        GmsBarcodeScanning.getClient(ctx, opts).startScan()
            .addOnSuccessListener { b -> b.rawValue?.let(::pairWith) }
            .addOnFailureListener { error = "The scanner couldn't start: ${it.message}. You can paste the code instead." }
    }

    // Ask for local network access first: without it Android blocks the connection to the PC.
    var afterGrant by remember { mutableStateOf<(() -> Unit)?>(null) }
    val localNet = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        val next = afterGrant
        afterGrant = null
        if (ok) next?.invoke() else error = "$appName needs “Nearby devices” to reach your PC on Wi-Fi. Allow it in the app's settings."
    }
    fun withLocalNetwork(action: () -> Unit) {
        if (needsLocalNetwork(ctx)) {
            afterGrant = action
            localNet.launch(LOCAL_NETWORK)
        } else {
            action()
        }
    }
    fun scan() = withLocalNetwork(::startScan)

    Column(
        Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background).statusBarsPadding().navigationBarsPadding()
            .verticalScroll(rememberScrollState()),
    ) {
        BigTitle("Connect to your PC", "Your phone and PC talk directly and privately. Nothing is stored in the cloud.")
        Section {
            Row2("Open $appName on your PC", "It shows a code under “Pair a phone”.", Ico.Pc)
            Divider()
            Row2("Scan the code", "Any network works — same Wi-Fi is fastest.", Ico.Scan)
        }
        Spacer(Modifier.height(24.dp))
        Column(Modifier.padding(horizontal = 24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (busy) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    CircularProgressIndicator(Modifier.size(22.dp), strokeWidth = 2.5.dp)
                    Spacer(Modifier.width(12.dp))
                    Text("Connecting to your PC…")
                }
            } else {
                Button(onClick = ::scan, modifier = Modifier.fillMaxWidth().height(54.dp)) {
                    Ic(Ico.Scan, 20.dp)
                    Spacer(Modifier.width(10.dp))
                    Text("Scan code")
                }
                TextButton(onClick = { manual = !manual }, modifier = Modifier.fillMaxWidth()) { Text("Paste the code instead") }
            }
            if (manual && !busy) {
                OutlinedTextField(code, { code = it }, label = { Text("Pairing code from your PC") }, modifier = Modifier.fillMaxWidth())
                OutlinedButton(onClick = { withLocalNetwork { pairWith(code) } }, enabled = code.isNotBlank(), modifier = Modifier.fillMaxWidth()) { Text("Connect") }
            }
            error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        }
    }
}

// ---- permissions onboarding ---------------------------------------------------------

fun ignoringBattery(ctx: Context) =
    ctx.getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(ctx.packageName)

fun requestBatteryIntent(ctx: Context) =
    Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:${ctx.packageName}"))

/** Android 17+ asks before an app may reach devices on your Wi-Fi, like your PC. */
const val LOCAL_NETWORK = "android.permission.ACCESS_LOCAL_NETWORK"

fun needsLocalNetwork(ctx: Context) = Build.VERSION.SDK_INT >= 37 &&
    ContextCompat.checkSelfPermission(ctx, LOCAL_NETWORK) != PackageManager.PERMISSION_GRANTED

fun hasPostNotifications(ctx: Context) = Build.VERSION.SDK_INT < 33 ||
    ContextCompat.checkSelfPermission(ctx, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

@Composable
fun PermissionsScreen(onDone: () -> Unit) {
    val ctx = LocalContext.current
    val appName = stringResource(R.string.app_name)
    var tick by remember { mutableIntStateOf(0) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { tick++ }
    val notifLauncher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { tick++ }
    val pc = Core.pc

    // Re-read on every resume (the user comes back from system settings).
    val post = remember(tick) { hasPostNotifications(ctx) }
    val listener = remember(tick) { NotifListener.hasAccess(ctx) }
    val battery = remember(tick) { ignoringBattery(ctx) }

    Column(
        Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background).statusBarsPadding().navigationBarsPadding()
            .verticalScroll(rememberScrollState()),
    ) {
        BigTitle("Connected to ${pc?.name ?: "your PC"}", "Three optional switches make it work best. Each one says why.")
        Section {
            PermissionRow(
                "Show notifications",
                "File progress, and a quiet “connected” status you can hide.",
                post,
            ) { if (Build.VERSION.SDK_INT >= 33) notifLauncher.launch(Manifest.permission.POST_NOTIFICATIONS) }
            Divider()
            PermissionRow(
                "Send notifications to your PC",
                "Android calls this “notification access”. Turn on $appName on the next screen.",
                listener,
            ) { ctx.startActivity(NotifListener.settingsIntent(ctx)) }
            Divider()
            PermissionRow(
                "Stay connected in the background",
                "Stops the phone from putting $appName to sleep. It uses no battery while idle.",
                battery,
            ) { ctx.startActivity(requestBatteryIntent(ctx)) }
        }
        Text(
            "No camera, location or contacts permission is needed. Received photos go to Gallery. Photo access is only asked for if you turn on sending screenshots.",
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier.padding(horizontal = 28.dp, vertical = 16.dp),
        )
        Button(onClick = onDone, modifier = Modifier.padding(horizontal = 24.dp).fillMaxWidth().height(54.dp)) {
            Text(if (post && listener && battery) "Done" else "Continue")
        }
        Spacer(Modifier.height(24.dp))
    }
}

@Composable
private fun PermissionRow(title: String, why: String, granted: Boolean, request: () -> Unit) {
    Row2(title, why, trailing = {
        if (granted) {
            Ic(Ico.Check, 24.dp, MaterialTheme.colorScheme.tertiary)
        } else {
            FilledTonalButton(onClick = request) { Text("Allow") }
        }
    })
}

// ---- home -----------------------------------------------------------------------------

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
            val bytes = ctx.contentResolver.openInputStream(image)?.use { it.readBytes() } ?: return "Couldn't read the image"
            if (bytes.size > 12 * 1024 * 1024) return "That image is too large for the clipboard — share it as a file instead"
            Core.sendClipboardImage(ctx.contentResolver.getType(image) ?: "image/png", bytes)
        }
        else -> "The clipboard is empty"
    }
}

@Composable
fun HomeScreen(openTouchpad: () -> Unit) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val peers by Core.peers.collectAsStateWithLifecycle()
    val transfers by Core.transfers.collectAsStateWithLifecycle()
    val tick by Core.historyTick.collectAsStateWithLifecycle()
    val direct by DirectLink.state.collectAsStateWithLifecycle()
    val update by Updates.available.collectAsStateWithLifecycle()
    val appName = stringResource(R.string.app_name)
    val pc = peers.firstOrNull { it.link.connected } ?: peers.lastOrNull()
    val recent = remember(tick, pc) { Core.history("", null).take(6) }
    var resumed by remember { mutableIntStateOf(0) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { resumed++ }
    val noLocalNetwork = remember(resumed) { needsLocalNetwork(ctx) }

    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) LinkService.sendUris(ctx, uris)
    }
    val nearby = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        if (ok) DirectLink.start() else Core.say("Needed to join your PC's direct Wi-Fi")
    }

    LazyColumn(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background), contentPadding = PaddingValues(bottom = 24.dp)) {
        item {
            BigTitle(pc?.name ?: "Your PC", pc?.statusText())
        }
        if (noLocalNetwork) {
            item {
                Section {
                    Row2(
                        "$appName can't reach your PC on Wi-Fi",
                        "Android needs your OK first. Open the settings, tap Permissions, then allow “Nearby devices”.",
                        Ico.Wifi,
                    )
                    Row(Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, bottom = 10.dp), horizontalArrangement = Arrangement.End) {
                        FilledTonalButton(onClick = {
                            ctx.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${ctx.packageName}")))
                        }) { Text("Open settings") }
                    }
                }
            }
        }
        update?.let { u ->
            item {
                Section {
                    Row2(
                        "$appName ${u.version} is available",
                        "Download it, then open the file to install. Your pairing and history stay.",
                        Ico.Download,
                    )
                    Row(Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, bottom = 10.dp), horizontalArrangement = Arrangement.End) {
                        TextButton(onClick = { Updates.dismiss() }) { Text("Later") }
                        Spacer(Modifier.width(8.dp))
                        FilledTonalButton(onClick = { openUri(ctx, u.apkUrl) }) { Text("Download") }
                    }
                }
            }
        }
        if (pc != null && !pc.link.connected) {
            item {
                Section {
                    Row2(
                        if (pc.link == Link.CONNECTING) "Looking for ${pc.name}…" else "${pc.name} isn't reachable right now",
                        "Notifications and clipboard will be delivered when it is. Files need both online.",
                        Ico.Wifi,
                        trailing = { IconButton(onClick = { Core.connectSoon() }) { Ic(Ico.Refresh) } },
                    )
                    if (DirectLink.available()) {
                        Divider()
                        Row2(
                            when (direct) {
                                DirectLink.State.Asking -> "Joining ${pc.name}'s direct Wi-Fi…"
                                DirectLink.State.Connected -> "On ${pc.name}'s direct Wi-Fi"
                                DirectLink.State.Failed -> "Couldn't join the direct Wi-Fi"
                                DirectLink.State.Off -> "No network? Connect directly"
                            },
                            "Works anywhere, no router or data needed. Android will ask you to confirm.",
                            trailing = {
                                if (direct == DirectLink.State.Connected || direct == DirectLink.State.Asking) {
                                    TextButton(onClick = { DirectLink.stop() }) { Text("Stop") }
                                } else {
                                    FilledTonalButton(onClick = {
                                        if (Build.VERSION.SDK_INT >= 33) nearby.launch(Manifest.permission.NEARBY_WIFI_DEVICES) else DirectLink.start()
                                    }) { Text("Connect") }
                                }
                            },
                        )
                    }
                }
            }
        }
        item {
            Row(Modifier.padding(horizontal = 16.dp, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                ActionTile("Send files", Ico.Upload, Modifier.weight(1f)) { pick.launch(arrayOf("*/*")) }
                ActionTile("Send clipboard", Ico.Clip, Modifier.weight(1f)) { scope.launch { Core.say(sendClipboardNow(ctx)) } }
                ActionTile("Touchpad", Ico.Touchpad, Modifier.weight(1f), openTouchpad)
            }
        }
        val list = transfers.values.toList().reversed().take(6)
        if (list.isNotEmpty()) {
            item {
                Section("Transfers") {
                    list.forEachIndexed { i, t ->
                        if (i > 0) Divider()
                        TransferRow(t)
                    }
                }
            }
        }
        item {
            Section("Recent") {
                if (recent.isEmpty()) {
                    Row2("Nothing yet", "Share a photo to “Send to PC”, or copy something on your PC.")
                }
                recent.forEachIndexed { i, e ->
                    if (i > 0) Divider()
                    HistoryRow(e)
                }
            }
        }
    }
}

@Composable
private fun ActionTile(label: String, icon: ImageVector, modifier: Modifier, onClick: () -> Unit) {
    Card(
        onClick = onClick,
        shape = MaterialTheme.shapes.large,
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
        modifier = modifier,
    ) {
        Column(Modifier.fillMaxWidth().padding(vertical = 18.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Box(
                Modifier.size(44.dp).clip(CircleShape).background(MaterialTheme.colorScheme.primaryContainer),
                contentAlignment = Alignment.Center,
            ) { Ic(icon, 22.dp, MaterialTheme.colorScheme.primary) }
            Spacer(Modifier.height(8.dp))
            Text(label, style = MaterialTheme.typography.labelLarge, maxLines = 1)
        }
    }
}

@Composable
private fun TransferRow(t: Transfer) {
    val ctx = LocalContext.current
    val pct = if (t.size > 0u) (t.done.toDouble() / t.size.toDouble()).toFloat() else 0f
    Column(Modifier.padding(horizontal = 20.dp, vertical = 12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            val loc = t.location
            if (t.status == TransferStatus.DONE && loc != null && Thumbs.isImage(t.name)) {
                Thumb(loc, 32.dp, { Thumbs.file(loc) }) { Ic(if (t.incoming) Ico.ArrowIn else Ico.ArrowOut, 20.dp, MaterialTheme.colorScheme.primary) }
            } else {
                Ic(if (t.incoming) Ico.ArrowIn else Ico.ArrowOut, 20.dp, MaterialTheme.colorScheme.primary)
            }
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(t.name, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    when (t.status) {
                        TransferStatus.ACTIVE -> "${(pct * 100).toInt()}% of ${size(t.size)}"
                        TransferStatus.DONE -> "${if (t.incoming) "Received" else "Sent"} · verified · ${size(t.size)}"
                        TransferStatus.FAILED -> t.error ?: "Failed"
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = if (t.status == TransferStatus.FAILED) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            when {
                t.status == TransferStatus.ACTIVE -> IconButton(onClick = { Core.node.value?.cancelTransfer(t.id) }) { Ic(Ico.X, 18.dp) }
                t.status == TransferStatus.DONE && t.incoming && t.location != null ->
                    TextButton(onClick = { openUri(ctx, t.location!!) }) { Text("Open") }
            }
        }
        if (t.status == TransferStatus.ACTIVE) {
            Spacer(Modifier.height(8.dp))
            LinearProgressIndicator(progress = { pct }, modifier = Modifier.fillMaxWidth())
        }
    }
}

fun openUri(ctx: Context, uri: String) {
    runCatching {
        ctx.startActivity(Intent(Intent.ACTION_VIEW).setData(Uri.parse(uri)).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
    }.onFailure { Core.say("No app can open this file") }
}

// ---- history -------------------------------------------------------------------------------

@Composable
fun HistoryRow(e: HistoryEntry, onDelete: (() -> Unit)? = null) {
    val ctx = LocalContext.current
    Row2(
        e.title,
        "${if (e.incoming) "From" else "To"} ${e.peer} · ${ago(e.atMs)}",
        when (e.kind) {
            EntryKind.FILE -> Ico.File
            EntryKind.CLIPBOARD -> Ico.Clip
            EntryKind.NOTIFICATION -> Ico.Bell
        },
        onClick = {
            when {
                e.kind == EntryKind.CLIPBOARD && e.payload.isNotEmpty() -> {
                    ctx.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("History", e.payload))
                    Core.say("Copied")
                }
                e.kind == EntryKind.FILE && e.payload.startsWith("content://") -> openUri(ctx, e.payload)
            }
        },
        trailing = onDelete?.let { { IconButton(onClick = it) { Ic(Ico.Trash, 18.dp, MaterialTheme.colorScheme.onSurfaceVariant) } } },
        leading = if (e.hasThumb) ({
            Thumb(e.id, 38.dp, { Thumbs.history(e.id) }) {
                Box(Modifier.size(38.dp).clip(CircleShape).background(MaterialTheme.colorScheme.primaryContainer), contentAlignment = Alignment.Center) {
                    Ic(Ico.File, 20.dp, MaterialTheme.colorScheme.primary)
                }
            }
        }) else null,
    )
}

@Composable
fun HistoryScreen() {
    val tick by Core.historyTick.collectAsStateWithLifecycle()
    var query by remember { mutableStateOf("") }
    var kind by remember { mutableStateOf<EntryKind?>(null) }
    var imagesOnly by remember { mutableStateOf(false) }
    var local by remember { mutableIntStateOf(0) }
    val items = remember(tick, query, kind, imagesOnly, local) {
        Core.history(query, kind).let { all -> if (imagesOnly) all.filter { it.hasThumb } else all }
    }
    var confirmClear by remember { mutableStateOf(false) }

    LazyColumn(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background), contentPadding = PaddingValues(bottom = 24.dp)) {
        item { BigTitle("History") }
        item {
            OutlinedTextField(
                query, { query = it },
                leadingIcon = { Ic(Ico.Search, 20.dp) },
                placeholder = { Text("Search") },
                singleLine = true,
                shape = MaterialTheme.shapes.large,
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
            )
            Row(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilterChip(selected = kind == null && !imagesOnly, onClick = { kind = null; imagesOnly = false }, label = { Text("All") })
                FilterChip(selected = imagesOnly, onClick = { kind = null; imagesOnly = true }, label = { Text("Images") })
                listOf(EntryKind.FILE to "Files", EntryKind.CLIPBOARD to "Clipboard", EntryKind.NOTIFICATION to "Alerts")
                    .forEach { (k, label) -> FilterChip(selected = kind == k, onClick = { kind = k; imagesOnly = false }, label = { Text(label) }) }
            }
        }
        if (items.isEmpty()) {
            item { Text(if (query.isEmpty() && kind == null && !imagesOnly) "Nothing here yet." else "Nothing matches.", Modifier.padding(28.dp), color = MaterialTheme.colorScheme.onSurfaceVariant) }
        } else {
            item {
                Section {
                    items.forEachIndexed { i, e ->
                        if (i > 0) Divider()
                        HistoryRow(e) {
                            Core.node.value?.historyDelete(e.id)
                            local++
                        }
                    }
                }
            }
            item {
                TextButton(onClick = { confirmClear = true }, modifier = Modifier.padding(horizontal = 16.dp)) { Text("Clear all history") }
            }
        }
    }
    if (confirmClear) {
        AlertDialog(
            onDismissRequest = { confirmClear = false },
            title = { Text("Clear history?") },
            text = { Text("This removes the list on this phone. Received files stay where they are.") },
            confirmButton = { TextButton(onClick = { Core.node.value?.historyClear(); local++; confirmClear = false }) { Text("Clear") } },
            dismissButton = { TextButton(onClick = { confirmClear = false }) { Text("Cancel") } },
        )
    }
}

// ---- settings ----------------------------------------------------------------------------------

@Composable
fun SettingsScreen() {
    val ctx = LocalContext.current
    val appName = stringResource(R.string.app_name)
    val scope = rememberCoroutineScope()
    val prefs by Core.prefs.values.collectAsStateWithLifecycle()
    val peers by Core.peers.collectAsStateWithLifecycle()
    var tick by remember { mutableIntStateOf(0) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { tick++ }
    val listener = remember(tick) { NotifListener.hasAccess(ctx) }
    val battery = remember(tick) { ignoringBattery(ctx) }
    var unpairing by remember { mutableStateOf<uniffi.tandem_ffi.PeerInfo?>(null) }
    var updateText by remember { mutableStateOf<String?>(null) }
    val shotsAllowed = remember(tick) { ScreenshotWatcher.allowed(ctx) }
    val photoAccess = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        tick++
        if (ok) {
            Core.prefs.setSendScreenshots(true)
            LinkService.start(ctx)
        } else {
            Core.say("Choose “Allow all” so $appName can see new screenshots")
        }
    }

    val tree = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null) {
            ctx.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
            Core.prefs.setSaveTree(uri.toString())
        }
    }

    LazyColumn(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background), contentPadding = PaddingValues(bottom = 32.dp)) {
        item { BigTitle("Settings") }
        item {
            Section("Paired PC") {
                peers.forEach { p ->
                    Row2(p.name, p.statusText(), Ico.Pc, trailing = { TextButton(onClick = { unpairing = p }) { Text("Unpair") } })
                }
            }
        }
        item {
            Section("Notifications") {
                Row2("Show phone notifications on the PC", null, trailing = {
                    Switch(prefs.mirrorNotifications, { Core.prefs.setMirror(it) })
                })
                Divider()
                Row2(
                    "Notification access",
                    if (listener) "Allowed" else "Needed to read notifications — tap to allow",
                    onClick = { ctx.startActivity(NotifListener.settingsIntent(ctx)) },
                )
            }
        }
        item {
            Section("Screenshots") {
                Row2(
                    "Send screenshots to the PC",
                    "Take a screenshot here, then paste it on the PC with Ctrl+V. Needs access to your photos.",
                    trailing = {
                        Switch(prefs.sendScreenshots && shotsAllowed, { on ->
                            when {
                                !on -> Core.prefs.setSendScreenshots(false).also { LinkService.start(ctx) }
                                shotsAllowed -> Core.prefs.setSendScreenshots(true).also { LinkService.start(ctx) }
                                else -> photoAccess.launch(ScreenshotWatcher.permission)
                            }
                        })
                    },
                )
                Divider()
                Row2(
                    "Screenshots from the PC",
                    "Arrive on this phone's clipboard when “Screenshots and copied images” is on in $appName on the PC.",
                )
            }
        }
        item {
            Section("Clipboard") {
                Row2("Put the PC's clipboard on this phone", "Copy text or an image on the PC, paste here.", trailing = {
                    Switch(prefs.applyClipboard, { Core.prefs.setApplyClipboard(it) })
                })
                Divider()
                Row2(
                    "Sending from the phone",
                    "Android only lets the app on screen read the clipboard. Use the “Send clipboard” tile in Quick Settings, the widget, or the button on Home.",
                )
            }
        }
        item {
            Section("Received files") {
                val where = prefs.saveTreeUri?.let { Uri.parse(it).lastPathSegment?.substringAfter(':')?.ifEmpty { "Chosen folder" } }
                Row2(
                    "Save to",
                    where ?: "Photos & videos → Gallery (Pictures/${ReceivedFilesImpl.APP_FOLDER}), other files → Download/${ReceivedFilesImpl.APP_FOLDER}",
                    onClick = { tree.launch(null) },
                    trailing = if (where != null) ({ TextButton(onClick = { Core.prefs.setSaveTree(null) }) { Text("Reset") } }) else null,
                )
            }
        }
        item {
            Section("History") {
                Row(Modifier.padding(horizontal = 16.dp, vertical = 12.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    listOf(7 to "Week", 30 to "Month", 365 to "Year", 0 to "Forever").forEach { (d, label) ->
                        FilterChip(selected = prefs.historyDays == d, onClick = {
                            Core.prefs.setHistoryDays(d)
                            Core.node.value?.historyPrune(d.toUInt())
                        }, label = { Text(label) })
                    }
                }
            }
        }
        item {
            Section("Battery") {
                Row2(
                    if (battery) "Allowed to stay connected" else "May be put to sleep",
                    "$appName holds no wake locks and never polls. Off your home Wi-Fi it disconnects until you need it.",
                    onClick = if (battery) null else ({ ctx.startActivity(requestBatteryIntent(ctx)) }),
                )
            }
        }
        if (Updates.enabled) {
            item {
                Section("Updates") {
                    Row2(
                        "Check for updates",
                        updateText ?: "$appName checks when you open it, at most every few hours.",
                        onClick = {
                            updateText = "Checking…"
                            scope.launch { updateText = Updates.checkNow() }
                        },
                    )
                }
            }
        }
        item {
            Text(
                "$appName ${ctx.packageManager.getPackageInfo(ctx.packageName, 0).versionName} · end-to-end encrypted (Noise) · this phone: ${Core.deviceName}",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(28.dp),
            )
        }
    }

    unpairing?.let { p ->
        AlertDialog(
            onDismissRequest = { unpairing = null },
            title = { Text("Unpair ${p.name}?") },
            text = { Text("You'll need to scan a new code to connect again.") },
            confirmButton = {
                TextButton(onClick = {
                    unpairing = null
                    scope.launch { runCatching { Core.unpair(p.id) } }
                }) { Text("Unpair") }
            },
            dismissButton = { TextButton(onClick = { unpairing = null }) { Text("Cancel") } },
        )
    }
}
