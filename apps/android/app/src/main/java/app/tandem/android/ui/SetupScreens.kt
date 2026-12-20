package app.tandem.android.ui

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import app.tandem.android.R
import app.tandem.android.core.Core
import app.tandem.android.core.userMessage
import app.tandem.android.service.NotifListener
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import kotlinx.coroutines.launch

// Pairing, then the permissions: what you see before the tabs.

@Composable
fun Centered(text: String) {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        Text(text, color = LocalSkin.current.soft, modifier = Modifier.padding(32.dp))
    }
}

/** A full-height page: buttons at the bottom, the rest centered above them when it fits. */
@Composable
private fun Page(bottom: @Composable ColumnScope.() -> Unit, middle: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxSize().imePadding().statusBarsPadding().navigationBarsPadding().padding(horizontal = 20.dp)) {
        Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
            Column(Modifier.verticalScroll(rememberScrollState()).padding(vertical = 24.dp), content = middle)
        }
        bottom()
    }
}

@Composable
private fun Big(text: String, modifier: Modifier = Modifier) =
    Text(text, modifier.semantics { heading() }, fontSize = 34.sp, lineHeight = 41.sp, fontWeight = FontWeight.SemiBold)

// ---- pairing --------------------------------------------------------------------

/** [wasLinked]: shown right after unpairing, so the rings slide apart first. */
@Composable
fun PairScreen(wasLinked: Boolean) {
    val ctx = LocalContext.current
    val appName = stringResource(R.string.app_name)
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var manual by remember { mutableStateOf(false) }
    var code by remember { mutableStateOf(TextFieldValue()) }

    fun pairWith(qr: String) {
        busy = true
        error = null
        scope.launch {
            try {
                Core.pair(qr)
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

    PairView(
        wasLinked, busy, error, manual, code,
        onCode = { code = it },
        onScan = { withLocalNetwork(::startScan) },
        onManual = { manual = !manual },
        onConnect = { withLocalNetwork { pairWith(code.text) } },
    )
}

@Composable
fun PairView(
    wasLinked: Boolean,
    busy: Boolean,
    error: String?,
    manual: Boolean,
    code: TextFieldValue,
    onCode: (TextFieldValue) -> Unit,
    onScan: () -> Unit,
    onManual: () -> Unit,
    onConnect: () -> Unit,
) {
    val appName = stringResource(R.string.app_name)
    Page(bottom = {
        Column(Modifier.padding(bottom = 18.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            error?.let { Text(it, color = Bad) }
            if (manual && !busy) {
                Field(code, onCode, "Code from your PC", null)
                Btn("Link", onConnect, Modifier.fillMaxWidth(), enabled = code.text.isNotBlank())
            }
            Btn(if (busy) "Linking…" else "Scan code", onScan, Modifier.fillMaxWidth(), Ico.Scan, primary = true, enabled = !busy, height = 60.dp)
            TextBtn(if (manual) "Hide the code box" else "Paste the code instead", onManual, Modifier.fillMaxWidth())
        }
    }) {
        Rings(Mark.Waiting, 174.dp, "Waiting for your PC", from = if (wasLinked) Mark.Linked else Mark.Waiting)
        Big("Link this phone\nto your PC", Modifier.padding(top = 26.dp))
        Text("Files, clipboard and notifications, end-to-end encrypted.", Modifier.padding(top = 10.dp, bottom = 32.dp), color = LocalSkin.current.soft)
        Step(1, "Open $appName on your PC", "It shows a code right away.")
        Spacer(Modifier.height(20.dp))
        Step(2, "Scan the code with this phone", "Same Wi-Fi is fastest.")
    }
}

@Composable
private fun Step(n: Int, title: String, sub: String) {
    val skin = LocalSkin.current
    Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
        Box(Modifier.size(30.dp).clip(CircleShape).background(skin.control), contentAlignment = Alignment.Center) {
            Text("$n", fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
        }
        Column {
            Text(title, fontWeight = FontWeight.SemiBold)
            Text(sub, color = skin.soft, fontSize = 15.sp)
        }
    }
}

// ---- permissions ---------------------------------------------------------

fun ignoringBattery(ctx: Context) =
    ctx.getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(ctx.packageName)

fun requestBatteryIntent(ctx: Context) =
    Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:${ctx.packageName}"))

/** Android 17+ asks before an app may reach devices on your Wi-Fi, like your PC. */
const val LOCAL_NETWORK = "android.permission.ACCESS_LOCAL_NETWORK"

fun needsLocalNetwork(ctx: Context) = Build.VERSION.SDK_INT >= 37 &&
    ContextCompat.checkSelfPermission(ctx, LOCAL_NETWORK) != PackageManager.PERMISSION_GRANTED

fun hasPostNotifications(ctx: Context) =
    ContextCompat.checkSelfPermission(ctx, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

@Composable
fun PermissionsScreen(onDone: () -> Unit) {
    val ctx = LocalContext.current
    var tick by remember { mutableIntStateOf(0) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { tick++ }
    val notifLauncher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { tick++ }

    // Re-read on every resume (the user comes back from system settings).
    PermissionsView(
        pc = Core.pc?.name ?: "your PC",
        post = remember(tick) { hasPostNotifications(ctx) },
        listener = remember(tick) { NotifListener.hasAccess(ctx) },
        battery = remember(tick) { ignoringBattery(ctx) },
        onPost = { notifLauncher.launch(Manifest.permission.POST_NOTIFICATIONS) },
        onListener = { ctx.startActivity(NotifListener.settingsIntent(ctx)) },
        onBattery = { ctx.startActivity(requestBatteryIntent(ctx)) },
        onDone = onDone,
    )
}

@Composable
fun PermissionsView(
    pc: String,
    post: Boolean,
    listener: Boolean,
    battery: Boolean,
    onPost: () -> Unit,
    onListener: () -> Unit,
    onBattery: () -> Unit,
    onDone: () -> Unit,
) {
    val appName = stringResource(R.string.app_name)
    // The first one still missing gets the colored button.
    val next = listOf(post, listener, battery).indexOf(false)
    Page(bottom = {
        Btn(if (next < 0) "Done" else "Continue", onDone, Modifier.fillMaxWidth().padding(bottom = 22.dp), primary = next < 0, height = 60.dp)
    }) {
        // This screen opens because the link was just made: the rings join here.
        Rings(Mark.Linked, 150.dp, "Phone and PC linked", from = Mark.Apart)
        Big("Linked to $pc", Modifier.padding(top = 24.dp))
        Text("Three permissions make it work best. All are optional.", Modifier.padding(top = 10.dp, bottom = 24.dp), color = LocalSkin.current.soft)
        Panel {
            Permission("Show status and progress", "File progress, and a quiet “connected” note you can hide.", post, next == 0, onPost)
            Line()
            Permission("Read notifications", "So they show up on your PC. Turn on $appName on the next screen.", listener, next == 1, onListener)
            Line()
            Permission("Run in the background", "Keeps Android from putting the link to sleep.", battery, next == 2, onBattery)
        }
        Small("$appName never asks for location or contacts.", Modifier.padding(top = 24.dp))
    }
}

@Composable
private fun Permission(title: String, why: String, granted: Boolean, next: Boolean, request: () -> Unit) {
    Row(Modifier.padding(16.dp), horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(title, fontWeight = FontWeight.SemiBold)
            Small(why, Modifier.padding(top = 2.dp))
        }
        if (granted) {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                Ic(Ico.Check, 20.dp, Good)
                Small("On", color = Good)
            }
        } else {
            Btn("Allow", request, primary = next, height = 48.dp, small = true)
        }
    }
}
