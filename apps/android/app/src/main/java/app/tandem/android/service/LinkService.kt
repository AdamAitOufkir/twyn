package app.tandem.android.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.net.Uri
import android.os.BatteryManager
import android.os.Build
import android.os.IBinder
import androidx.core.content.ContextCompat
import app.tandem.android.R
import app.tandem.android.core.Core
import app.tandem.android.core.UriFile
import app.tandem.android.core.connected
import app.tandem.android.core.statusText
import app.tandem.android.ui.ClipboardActivity
import app.tandem.android.ui.MainActivity
import uniffi.tandem_ffi.Transfer
import uniffi.tandem_ffi.TransferStatus

/**
 * Keeps the process alive with a minimal, silent notification so the PC can
 * reach the phone. Holds no wake locks and runs no timers: it only reacts to
 * screen-on (to reconnect promptly) and battery changes (shown on the PC).
 */
class LinkService : Service() {
    private var lastBattery: Pair<Int, Boolean>? = null
    private val screenshots by lazy { ScreenshotWatcher(this) }

    private val screenOn = object : BroadcastReceiver() {
        override fun onReceive(c: Context, i: Intent) = Core.connectSoon()
    }

    private val battery = object : BroadcastReceiver() {
        override fun onReceive(c: Context, i: Intent) {
            val level = i.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)
            val scale = i.getIntExtra(BatteryManager.EXTRA_SCALE, 100)
            val status = i.getIntExtra(BatteryManager.EXTRA_STATUS, -1)
            val charging = status == BatteryManager.BATTERY_STATUS_CHARGING || status == BatteryManager.BATTERY_STATUS_FULL
            val pct = if (level >= 0 && scale > 0) level * 100 / scale else -1
            val now = pct to charging
            if (now != lastBattery) {
                lastBattery = now
                Core.sendStatus(pct.takeIf { it >= 0 }, charging)
            }
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        channels(this)
        val type = if (Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE else 0
        startForeground(ID_LINK, linkNotification(this), type)
        ContextCompat.registerReceiver(this, screenOn, IntentFilter(Intent.ACTION_USER_PRESENT), ContextCompat.RECEIVER_NOT_EXPORTED)
        ContextCompat.registerReceiver(this, battery, IntentFilter(Intent.ACTION_BATTERY_CHANGED), ContextCompat.RECEIVER_NOT_EXPORTED)
        screenshots.sync()
        app.tandem.android.core.WallpaperSync.watch(this)
    }

    override fun onDestroy() {
        runCatching { unregisterReceiver(screenOn) }
        runCatching { unregisterReceiver(battery) }
        screenshots.stop()
        super.onDestroy()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_SEND -> {
                // URIs arrive with read grants that last while this service runs.
                val uris = buildList {
                    intent.clipData?.let { cd -> for (i in 0 until cd.itemCount) cd.getItemAt(i).uri?.let(::add) }
                }
                val files = uris.mapNotNull { runCatching { UriFile(this, it) }.getOrNull() }
                val n = Core.sendFiles(files)
                if (n > 0) Core.say("Sending $n file${if (n == 1) "" else "s"}")
            }
            else -> {
                refreshNotification(this)
                screenshots.sync() // the setting or the photo permission may have changed
            }
        }
        lastBattery = null // resend on (re)connect
        return START_STICKY
    }

    companion object {
        private const val CH_LINK = "link"
        private const val CH_FILES = "files"
        private const val ID_LINK = 1
        const val ACTION_SEND = "app.tandem.SEND_FILES"

        fun start(ctx: Context) {
            runCatching { ContextCompat.startForegroundService(ctx, Intent(ctx, LinkService::class.java)) }
        }

        fun stop(ctx: Context) {
            ctx.stopService(Intent(ctx, LinkService::class.java))
        }

        fun sendUris(ctx: Context, uris: List<Uri>) {
            if (uris.isEmpty()) return
            val clip = ClipData.newRawUri("files", uris[0]).apply { uris.drop(1).forEach { addItem(ClipData.Item(it)) } }
            val i = Intent(ctx, LinkService::class.java).setAction(ACTION_SEND).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            i.clipData = clip
            ContextCompat.startForegroundService(ctx, i)
        }

        fun refresh(ctx: Context) = refreshNotification(ctx)

        private fun channels(ctx: Context) {
            val nm = ctx.getSystemService(NotificationManager::class.java)
            nm.createNotificationChannel(
                NotificationChannel(CH_LINK, ctx.getString(R.string.channel_link), NotificationManager.IMPORTANCE_MIN).apply {
                    setShowBadge(false)
                    description = "Shows that ${ctx.getString(R.string.app_name)} is ready. You can hide this channel; the connection keeps working."
                },
            )
            nm.createNotificationChannel(
                NotificationChannel(CH_FILES, ctx.getString(R.string.channel_files), NotificationManager.IMPORTANCE_LOW).apply { setShowBadge(false) },
            )
        }

        private fun linkNotification(ctx: Context): Notification {
            val pc = Core.pc
            val open = PendingIntent.getActivity(ctx, 0, Intent(ctx, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
            val clip = PendingIntent.getActivity(
                ctx, 1, Intent(ctx, ClipboardActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE,
            )
            return Notification.Builder(ctx, CH_LINK)
                .setSmallIcon(R.drawable.ic_stat_tandem)
                .setContentTitle(pc?.let { if (it.link.connected) "Connected to ${it.name}" else it.name } ?: ctx.getString(R.string.app_name))
                .setContentText(pc?.statusText() ?: "Not paired")
                .setContentIntent(open)
                .setOngoing(true)
                .setShowWhen(false)
                .setCategory(Notification.CATEGORY_SERVICE)
                .setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_DEFERRED)
                .addAction(Notification.Action.Builder(null, "Send clipboard", clip).build())
                .build()
        }

        private fun refreshNotification(ctx: Context) {
            channels(ctx)
            runCatching { ctx.getSystemService(NotificationManager::class.java).notify(ID_LINK, linkNotification(ctx)) }
        }

        /** Progress while a transfer runs; a tap-to-open notification when a file arrives. */
        fun transferUpdate(ctx: Context, t: Transfer) {
            channels(ctx)
            val nm = ctx.getSystemService(NotificationManager::class.java)
            val id = 1000 + (t.id.hashCode() and 0xffff)
            val b = Notification.Builder(ctx, CH_FILES).setSmallIcon(R.drawable.ic_stat_tandem).setOnlyAlertOnce(true)
            when (t.status) {
                TransferStatus.ACTIVE -> {
                    val pct = if (t.size > 0u) (t.done.toDouble() / t.size.toDouble() * 100).toInt() else 0
                    b.setContentTitle(if (t.incoming) "Receiving ${t.name}" else "Sending ${t.name}")
                        .setProgress(100, pct, false)
                        .setOngoing(true)
                }
                TransferStatus.DONE -> {
                    b.setContentTitle(if (t.incoming) "Received ${t.name}" else "Sent ${t.name}")
                        .setContentText(if (t.incoming) "From ${t.peer} · tap to open" else "To ${t.peer}")
                        .setAutoCancel(true)
                    t.location?.takeIf { t.incoming }?.let { loc ->
                        val view = Intent(Intent.ACTION_VIEW).setData(Uri.parse(loc))
                            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
                        b.setContentIntent(PendingIntent.getActivity(ctx, id, view, PendingIntent.FLAG_IMMUTABLE))
                    }
                    if (!t.incoming) {
                        nm.cancel(id)
                        return
                    }
                }
                TransferStatus.FAILED -> b.setContentTitle("Couldn't ${if (t.incoming) "receive" else "send"} ${t.name}")
                    .setContentText(t.error ?: "Transfer failed").setAutoCancel(true)
            }
            runCatching { nm.notify(id, b.build()) }
        }
    }
}
