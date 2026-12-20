package app.tandem.android.core

import android.annotation.SuppressLint
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.util.Log
import androidx.core.content.FileProvider
import app.tandem.android.service.LinkService
import app.tandem.android.service.NotifListener
import app.tandem.android.service.StatusWidget
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import uniffi.tandem_ffi.Delivered
import uniffi.tandem_ffi.HistoryEntry
import uniffi.tandem_ffi.Incoming
import uniffi.tandem_ffi.Input
import uniffi.tandem_ffi.Link
import uniffi.tandem_ffi.Listener
import uniffi.tandem_ffi.OutgoingFile
import uniffi.tandem_ffi.PeerInfo
import uniffi.tandem_ffi.PhoneNotification
import uniffi.tandem_ffi.TandemException
import uniffi.tandem_ffi.TandemNode
import uniffi.tandem_ffi.ThumbInput
import uniffi.tandem_ffi.Transfer
import uniffi.tandem_ffi.TransferStatus
import uniffi.tandem_ffi.startNode

private const val TAG = "Tandem"

/**
 * Process-wide owner of the Rust node. Everything event-driven: network
 * callbacks, screen-on, user actions. Nothing polls.
 */
@SuppressLint("StaticFieldLeak")
object Core {
    lateinit var ctx: Context
        private set
    lateinit var prefs: Prefs
        private set

    val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val startLock = Mutex()
    private val _node = MutableStateFlow<TandemNode?>(null)
    val node: StateFlow<TandemNode?> = _node

    private val _peers = MutableStateFlow<List<PeerInfo>>(emptyList())
    val peers: StateFlow<List<PeerInfo>> = _peers

    private val _transfers = MutableStateFlow<Map<String, Transfer>>(emptyMap())
    val transfers: StateFlow<Map<String, Transfer>> = _transfers

    /** Bumped whenever history changes, so lists reload. */
    private val _historyTick = MutableStateFlow(0)
    val historyTick: StateFlow<Int> = _historyTick

    /** Short user-facing messages (shown as snackbars). */
    private val _messages = MutableSharedFlow<String>(extraBufferCapacity = 8)
    val messages: SharedFlow<String> = _messages

    private val _startError = MutableStateFlow<String?>(null)
    val startError: StateFlow<String?> = _startError

    private val main = Handler(Looper.getMainLooper())
    private var netJob: Job? = null

    fun init(app: Context) {
        ctx = app
        prefs = Prefs(app)
        start()
    }

    fun say(msg: String) {
        _messages.tryEmit(msg)
    }

    val deviceName: String
        get() = Settings.Global.getString(ctx.contentResolver, Settings.Global.DEVICE_NAME)?.takeIf { it.isNotBlank() }
            ?: "${Build.MANUFACTURER.replaceFirstChar { it.uppercase() }} ${Build.MODEL}"

    fun start() {
        scope.launch {
            startLock.withLock {
                if (_node.value != null) return@withLock
                try {
                    val n = startNode(
                        File(ctx.filesDir, "node").absolutePath,
                        deviceName,
                        prefs.v.historyDays.toUInt(),
                        ReceivedFilesImpl(ctx, prefs),
                        listener,
                    )
                    // Peers first, or the pairing screen would flash at start.
                    _peers.value = n.peers()
                    _node.value = n
                    _startError.value = null
                    watchNetwork()
                    if (n.peers().isNotEmpty()) LinkService.start(ctx)
                } catch (e: Throwable) {
                    Log.e(TAG, "start failed", e)
                    _startError.value = e.userMessage
                }
            }
        }
    }

    /** Wait for the node (it starts in well under a second). */
    suspend fun node(): TandemNode = _node.value ?: _node.first { it != null }!!

    val paired get() = _peers.value.isNotEmpty()

    val pc: PeerInfo? get() = _peers.value.let { ps -> ps.firstOrNull { it.link.connected } ?: ps.lastOrNull() }

    // ---- actions -------------------------------------------------------------

    suspend fun pair(qr: String): PeerInfo {
        val n = node()
        val p = withMulticast { n.pair(qr.trim()) }
        // First, so that Home doesn't flash before the "Linked" screen.
        prefs.setOnboarded(false)
        _peers.value = n.peers()
        LinkService.start(ctx)
        return p
    }

    fun connectSoon() {
        scope.launch {
            val n = node()
            if (!paired) return@launch
            withMulticast { n.connect() }
        }
    }

    suspend fun sendClipboardText(text: String): String = deliver { it.sendClipboardText(text) }

    suspend fun sendClipboardImage(mime: String, data: ByteArray): String = deliver { it.sendClipboardImage(mime, data) }

    private suspend fun deliver(f: suspend (TandemNode) -> Delivered): String = try {
        when (f(node())) {
            Delivered.NOW -> "Sent to ${pc?.name ?: "PC"}"
            Delivered.LATER -> "Will arrive when ${pc?.name ?: "your PC"} is online"
        }
    } catch (e: TandemException) {
        e.userMessage
    }

    fun sendFiles(files: List<OutgoingFile>): Int {
        val n = _node.value ?: return 0
        var count = 0
        for (f in files) {
            try {
                n.sendFile(f)
                count++
            } catch (e: TandemException) {
                say(e.userMessage)
            }
        }
        return count
    }

    fun sendInput(i: Input) {
        _node.value?.sendInput(i)
    }

    fun sendNotification(n: PhoneNotification) {
        scope.launch { runCatching { node().sendNotification(n) } }
    }

    fun notificationRemoved(key: String) {
        scope.launch { runCatching { node().notificationRemoved(key) } }
    }

    fun sendStatus(percent: Int?, charging: Boolean) {
        _node.value?.sendStatus(percent?.toUByte(), charging)
    }

    fun setForeground(on: Boolean) {
        _node.value?.setForeground(on)
    }

    suspend fun unpair(id: String) {
        val n = node()
        n.unpair(id)
        _peers.value = n.peers()
        if (_peers.value.isEmpty()) LinkService.stop(ctx)
    }

    fun history(query: String, kind: uniffi.tandem_ffi.EntryKind?): List<HistoryEntry> =
        _node.value?.history(query, kind, 300u) ?: emptyList()

    // ---- events from the node ---------------------------------------------------

    private val listener = object : Listener {
        override fun onLink(peer: PeerInfo) = peersChanged()
        override fun onHello(peer: PeerInfo, protocol: UShort) = WallpaperSync.onHello(protocol.toInt())
        override fun onPaired(peer: PeerInfo) = peersChanged()
        override fun onUnpaired(peer: PeerInfo) {
            peersChanged()
            say("${peer.name} unpaired")
        }

        override fun onHistory(e: HistoryEntry) {
            _historyTick.value++
        }

        override fun thumbnail(src: ThumbInput): ByteArray? = Thumbs.make(src)

        override fun onTransfer(t: Transfer) {
            // LinkedHashMap keeps insertion order: drop the oldest finished entry past 40.
            _transfers.value = LinkedHashMap(_transfers.value).also { m ->
                m[t.id] = t
                if (m.size > 40) m.entries.firstOrNull { it.value.status != TransferStatus.ACTIVE }?.let { m.remove(it.key) }
            }
            LinkService.transferUpdate(ctx, t)
        }

        override fun onIncoming(peer: PeerInfo, msg: Incoming) {
            when (msg) {
                is Incoming.ClipboardText -> if (prefs.v.applyClipboard) setClip(ClipData.newPlainText("From ${peer.name}", msg.text))
                is Incoming.ClipboardImage -> if (prefs.v.applyClipboard) setClipImage(msg.mime, msg.data, peer.name)
                is Incoming.NotificationDismiss -> NotifListener.instance?.dismiss(msg.key)
                is Incoming.NotificationAction -> NotifListener.instance?.act(msg.key, msg.actionId, null)
                is Incoming.NotificationReply -> NotifListener.instance?.act(msg.key, msg.actionId, msg.text)
                else -> {}
            }
        }
    }

    private fun peersChanged() {
        _peers.value = _node.value?.peers() ?: emptyList()
        main.post {
            LinkService.refresh(ctx)
            StatusWidget.refresh(ctx)
            app.tandem.android.service.ClipboardTile.refresh(ctx)
        }
    }

    private fun setClip(clip: ClipData) {
        main.post {
            val cm = ctx.getSystemService(ClipboardManager::class.java)
            cm.setPrimaryClip(clip)
        }
    }

    private fun setClipImage(mime: String, data: ByteArray, from: String) {
        val dir = File(ctx.cacheDir, "clip").apply { mkdirs() }
        dir.listFiles()?.forEach { it.delete() }
        val ext = MimeTypeMapCompat.ext(mime)
        val f = File(dir, "clipboard-${System.currentTimeMillis()}.$ext").apply { writeBytes(data) }
        val uri = FileProvider.getUriForFile(ctx, "${ctx.packageName}.files", f)
        setClip(ClipData.newUri(ctx.contentResolver, "From $from", uri))
    }

    // ---- network changes (event-driven) ----------------------------------------

    private fun watchNetwork() {
        val cm = ctx.getSystemService(ConnectivityManager::class.java)
        cm.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) = onNetworkChange()
            override fun onLost(network: Network) = onNetworkChange()
            private var lastWifi: Boolean? = null
            override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
                val wifi = caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
                if (wifi != lastWifi) {
                    lastWifi = wifi
                    onNetworkChange()
                }
            }
        })
    }

    private fun onNetworkChange() {
        // Debounce bursts (Wi-Fi ↔ mobile handover fires several callbacks).
        netJob?.cancel()
        netJob = scope.launch {
            delay(1200)
            val n = _node.value ?: return@launch
            if (!paired) return@launch
            withMulticast { n.networkChanged() }
        }
    }

    /** mDNS needs a multicast lock on Android; hold it only while discovering. */
    suspend fun <T> withMulticast(block: suspend () -> T): T {
        val wm = ctx.applicationContext.getSystemService(WifiManager::class.java)
        val lock = wm?.createMulticastLock("tandem-discovery")?.apply { setReferenceCounted(false) }
        return try {
            runCatching { lock?.acquire() }
            block()
        } finally {
            runCatching { lock?.release() }
        }
    }
}

val Link.connected get() = this == Link.CONNECTED_LAN || this == Link.CONNECTED_INTERNET

fun PeerInfo.statusText(): String = when (link) {
    Link.CONNECTED_LAN -> "Connected · same Wi-Fi"
    Link.CONNECTED_INTERNET -> "Connected · over the internet"
    Link.CONNECTING -> "Connecting…"
    Link.STANDBY -> "Ready · connects when needed"
    Link.OFFLINE -> "Not reachable right now"
}

object MimeTypeMapCompat {
    fun ext(mime: String) = android.webkit.MimeTypeMap.getSingleton().getExtensionFromMimeType(mime) ?: "png"
}

/** The human sentence inside an error (UniFFI's own message adds "msg=…"). */
val Throwable.userMessage: String
    get() = (this as? TandemException.Failed)?.msg ?: message ?: toString()
