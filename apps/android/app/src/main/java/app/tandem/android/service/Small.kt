package app.tandem.android.service

import android.annotation.SuppressLint
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import android.widget.RemoteViews
import app.tandem.android.R
import app.tandem.android.core.Core
import app.tandem.android.core.connected
import app.tandem.android.core.statusText
import app.tandem.android.ui.ClipboardActivity
import app.tandem.android.ui.MainActivity

/** Quick Settings tile: tap sends the clipboard; long-press opens the app. */
class ClipboardTile : TileService() {
    override fun onStartListening() = update()

    @SuppressLint("StartActivityAndCollapseDeprecated") // only on the pre-34 branch
    override fun onClick() {
        val i = Intent(this, ClipboardActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (Build.VERSION.SDK_INT >= 34) {
            startActivityAndCollapse(PendingIntent.getActivity(this, 0, i, PendingIntent.FLAG_IMMUTABLE))
        } else {
            @Suppress("DEPRECATION")
            startActivityAndCollapse(i)
        }
    }

    private fun update() {
        val t = qsTile ?: return
        val pc = Core.pc
        t.state = when {
            pc == null -> Tile.STATE_UNAVAILABLE
            pc.link.connected -> Tile.STATE_ACTIVE
            else -> Tile.STATE_INACTIVE
        }
        t.subtitle = pc?.name ?: "Not paired"
        t.updateTile()
    }

    companion object {
        fun refresh(ctx: Context) {
            runCatching { requestListeningState(ctx, ComponentName(ctx, ClipboardTile::class.java)) }
        }
    }
}

/** Home-screen widget: status plus Clipboard and Touchpad shortcuts. */
class StatusWidget : AppWidgetProvider() {
    override fun onUpdate(ctx: Context, mgr: AppWidgetManager, ids: IntArray) = refresh(ctx)

    companion object {
        fun refresh(ctx: Context) {
            val mgr = AppWidgetManager.getInstance(ctx)
            val ids = mgr.getAppWidgetIds(ComponentName(ctx, StatusWidget::class.java))
            if (ids.isEmpty()) return
            val pc = Core.pc
            val v = RemoteViews(ctx.packageName, R.layout.widget_status)
            v.setTextViewText(R.id.widget_title, pc?.name ?: ctx.getString(R.string.app_name))
            v.setTextViewText(R.id.widget_status, pc?.statusText() ?: "Tap to pair")
            val open = PendingIntent.getActivity(ctx, 10, Intent(ctx, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
            val clip = PendingIntent.getActivity(
                ctx, 11, Intent(ctx, ClipboardActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE,
            )
            val pad = PendingIntent.getActivity(
                ctx, 12, Intent(ctx, MainActivity::class.java).putExtra(MainActivity.EXTRA_SCREEN, "touchpad"),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            v.setOnClickPendingIntent(R.id.widget_root, open)
            v.setOnClickPendingIntent(R.id.widget_clip, clip)
            v.setOnClickPendingIntent(R.id.widget_pad, pad)
            mgr.updateAppWidget(ids, v)
        }
    }
}

/** Bring the link back after a reboot or an app update (only if paired). */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(ctx: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_BOOT_COMPLETED && intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
        // Core.init already ran (Application.onCreate); the node starts the service once
        // it has loaded and sees a paired PC.
        Core.start()
    }
}
