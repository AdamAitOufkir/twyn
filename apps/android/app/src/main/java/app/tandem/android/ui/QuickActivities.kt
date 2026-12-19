package app.tandem.android.ui

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.widget.Toast
import app.tandem.android.core.Core
import app.tandem.android.core.userMessage
import app.tandem.android.service.LinkService
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** "Send to PC" in the share sheet: files go through the service, plain text goes as clipboard. */
class ShareActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val i = intent
        if (!Core.paired) {
            Toast.makeText(this, "Pair with your PC first", Toast.LENGTH_SHORT).show()
            startActivity(Intent(this, MainActivity::class.java))
            finish()
            return
        }
        val uris: List<Uri> = when (i.action) {
            Intent.ACTION_SEND -> listOfNotNull(stream(i))
            Intent.ACTION_SEND_MULTIPLE -> streams(i)
            else -> emptyList()
        }
        if (uris.isNotEmpty()) {
            LinkService.sendUris(this, uris)
            Toast.makeText(this, "Sending ${uris.size} file${if (uris.size == 1) "" else "s"} to ${Core.pc?.name ?: "PC"}", Toast.LENGTH_SHORT).show()
            finish()
            return
        }
        val text = i.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString()
        if (text.isNullOrBlank()) {
            finish()
            return
        }
        Core.scope.launch {
            val msg = Core.sendClipboardText(text)
            withContext(Dispatchers.Main) {
                Toast.makeText(this@ShareActivity, msg, Toast.LENGTH_SHORT).show()
                finish()
            }
        }
    }

    @Suppress("DEPRECATION")
    private fun stream(i: Intent): Uri? =
        if (Build.VERSION.SDK_INT >= 33) i.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java) else i.getParcelableExtra(Intent.EXTRA_STREAM)

    @Suppress("DEPRECATION")
    private fun streams(i: Intent): List<Uri> =
        (if (Build.VERSION.SDK_INT >= 33) i.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java) else i.getParcelableArrayListExtra(Intent.EXTRA_STREAM))
            ?: emptyList()
}

/**
 * Invisible activity used by the tile, widget and notification button: Android
 * lets an app read the clipboard only while it has focus, so we take focus for a
 * moment, read, send and close.
 */
class ClipboardActivity : Activity() {
    private var done = false

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (!hasFocus || done) return
        done = true
        Core.scope.launch {
            val msg = runCatching { sendClipboardNow(this@ClipboardActivity) }.getOrElse { it.userMessage }
            withContext(Dispatchers.Main) {
                Toast.makeText(applicationContext, msg, Toast.LENGTH_SHORT).show()
                finish()
            }
        }
    }
}
