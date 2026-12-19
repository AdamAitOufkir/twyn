package app.tandem.android.service

import android.app.Notification
import android.app.RemoteInput
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Bundle
import android.provider.Settings
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import app.tandem.android.core.Core
import java.io.ByteArrayOutputStream
import uniffi.tandem_ffi.NotificationAction
import uniffi.tandem_ffi.PhoneNotification

/**
 * Mirrors notifications to the PC and carries out what the PC user does with
 * them (dismiss, action buttons, inline replies). Android binds and unbinds
 * this service itself; it costs nothing while no notifications arrive.
 */
class NotifListener : NotificationListenerService() {
    private val sent = HashMap<String, Int>() // key -> content hash, to skip no-op updates
    private val icons = HashMap<String, ByteArray?>()

    override fun onListenerConnected() {
        instance = this
    }

    override fun onListenerDisconnected() {
        if (instance === this) instance = null
    }

    override fun onNotificationPosted(sbn: StatusBarNotification) {
        val prefs = Core.prefs.v
        if (!prefs.mirrorNotifications || !Core.paired) return
        if (sbn.packageName == packageName || sbn.packageName in prefs.mutedApps) return
        val n = sbn.notification
        if (sbn.isOngoing || n.flags and Notification.FLAG_GROUP_SUMMARY != 0) return
        if (n.category in SKIP_CATEGORIES) return
        val ex = n.extras
        val title = ex.getCharSequence(Notification.EXTRA_TITLE)?.toString().orEmpty()
        val body = (ex.getCharSequence(Notification.EXTRA_BIG_TEXT) ?: ex.getCharSequence(Notification.EXTRA_TEXT))?.toString().orEmpty()
        if (title.isBlank() && body.isBlank()) return
        val hash = (title + "\u0000" + body).hashCode()
        if (sent[sbn.key] == hash) return
        sent[sbn.key] = hash

        val actions = n.actions.orEmpty().mapIndexedNotNull { i, a ->
            val reply = a.remoteInputs?.any { it.allowFreeFormInput } == true
            val label = a.title?.toString() ?: return@mapIndexedNotNull null
            NotificationAction(i.toString(), label, reply)
        }
        Core.sendNotification(
            PhoneNotification(
                key = sbn.key,
                appId = sbn.packageName,
                appName = appName(sbn.packageName),
                title = title,
                body = body.take(4000),
                postedAtMs = sbn.postTime.toULong(),
                iconPng = icon(sbn.packageName),
                actions = actions,
            ),
        )
    }

    override fun onNotificationRemoved(sbn: StatusBarNotification) {
        if (sent.remove(sbn.key) != null) Core.notificationRemoved(sbn.key)
    }

    /** The PC dismissed it. */
    fun dismiss(key: String) {
        sent.remove(key)
        runCatching { cancelNotification(key) }
    }

    /** The PC pressed an action button, or replied (text != null). */
    fun act(key: String, actionId: String, text: String?) {
        val sbn = runCatching { getActiveNotifications(arrayOf(key)) }.getOrNull()?.firstOrNull() ?: return
        val action = sbn.notification.actions?.getOrNull(actionId.toIntOrNull() ?: return) ?: return
        runCatching {
            if (text != null && action.remoteInputs != null) {
                val intent = Intent()
                val results = Bundle().apply { action.remoteInputs.forEach { putCharSequence(it.resultKey, text) } }
                RemoteInput.addResultsToIntent(action.remoteInputs, intent, results)
                action.actionIntent.send(this, 0, intent)
            } else {
                action.actionIntent.send()
            }
        }.onFailure { Core.say("Couldn't run that action on the phone") }
    }

    private fun appName(pkg: String): String = runCatching {
        packageManager.getApplicationLabel(packageManager.getApplicationInfo(pkg, 0)).toString()
    }.getOrDefault(pkg)

    private fun icon(pkg: String): ByteArray? = icons.getOrPut(pkg) {
        runCatching {
            val d = packageManager.getApplicationIcon(pkg)
            val bmp = Bitmap.createBitmap(64, 64, Bitmap.Config.ARGB_8888)
            d.setBounds(0, 0, 64, 64)
            d.draw(Canvas(bmp))
            ByteArrayOutputStream().also { bmp.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
        }.getOrNull()
    }

    companion object {
        @Volatile
        var instance: NotifListener? = null
            private set

        private val SKIP_CATEGORIES = setOf(
            Notification.CATEGORY_TRANSPORT,
            Notification.CATEGORY_SERVICE,
            Notification.CATEGORY_PROGRESS,
            Notification.CATEGORY_SYSTEM,
            Notification.CATEGORY_NAVIGATION,
        )

        fun hasAccess(ctx: Context): Boolean {
            val flat = Settings.Secure.getString(ctx.contentResolver, "enabled_notification_listeners") ?: return false
            val me = ComponentName(ctx, NotifListener::class.java)
            return flat.split(':').any { ComponentName.unflattenFromString(it) == me }
        }

        fun settingsIntent(ctx: Context): Intent =
            Intent(Settings.ACTION_NOTIFICATION_LISTENER_DETAIL_SETTINGS)
                .putExtra(Settings.EXTRA_NOTIFICATION_LISTENER_COMPONENT_NAME, ComponentName(ctx, NotifListener::class.java).flattenToString())
    }
}
