package app.tandem.android.ui

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.tandem.android.core.Core
import app.tandem.android.core.connected
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.pow
import uniffi.tandem_ffi.Button
import uniffi.tandem_ffi.Input
import uniffi.tandem_ffi.Key

/**
 * One finger moves (with pointer acceleration), tap = click, two-finger tap =
 * right click, two-finger drag = scroll, double-tap-and-drag = drag & drop.
 */
@Composable
fun TouchpadScreen() {
    val view = LocalView.current
    val peers by Core.peers.collectAsStateWithLifecycle()
    val live = peers.any { it.link.connected }
    // Sentinel keeps the IME's backspace working on an "empty" field.
    var field by remember { mutableStateOf(TextFieldValue(" ", TextRange(1))) }

    Column(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background).imePadding()) {
        BigTitle("Touchpad", if (live) "Move with one finger · tap to click · two fingers to scroll or right-click" else "Connect to your PC to use the touchpad")
        Box(
            Modifier.weight(1f).fillMaxWidth().padding(horizontal = 16.dp).clip(MaterialTheme.shapes.large)
                .background(MaterialTheme.colorScheme.surfaceContainer)
                .pointerInput(Unit) { trackpad { view.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK) } },
            contentAlignment = Alignment.Center,
        ) {
            Text("Touchpad", color = MaterialTheme.colorScheme.outline)
        }
        Row(Modifier.padding(horizontal = 16.dp, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            FilledTonalButton(onClick = { Core.sendInput(Input.Click(Button.LEFT, 1u)) }, modifier = Modifier.weight(1f).height(52.dp)) { Text("Left") }
            FilledTonalButton(onClick = { Core.sendInput(Input.Click(Button.RIGHT, 1u)) }, modifier = Modifier.weight(1f).height(52.dp)) { Text("Right") }
        }
        Row(
            Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            val keys = listOf(
                "Esc" to Key.Escape, "Tab" to Key.Tab, "←" to Key.Left, "↑" to Key.Up, "↓" to Key.Down, "→" to Key.Right,
                "⏯" to Key.PlayPause, "⏮" to Key.PrevTrack, "⏭" to Key.NextTrack, "🔉" to Key.VolumeDown, "🔊" to Key.VolumeUp, "🔇" to Key.Mute,
            )
            keys.forEach { (label, k) -> OutlinedButton(onClick = { Core.sendInput(Input.Key(k, 0u)) }) { Text(label) } }
        }
        OutlinedTextField(
            value = field,
            onValueChange = { v ->
                val old = field.text
                val new = v.text
                when {
                    new.length < old.length && new.length < 1 -> Core.sendInput(Input.Key(Key.Backspace, 0u))
                    new.length < old.length -> repeat(old.length - new.length) { Core.sendInput(Input.Key(Key.Backspace, 0u)) }
                    new.startsWith(old) && new.length > old.length -> Core.sendInput(Input.Text(new.substring(old.length)))
                    new != old -> Core.sendInput(Input.Text(new.trimStart()))
                }
                // Keep a short buffer so autocorrect works, reset when it grows.
                field = if (new.length > 40 || new.isEmpty()) TextFieldValue(" ", TextRange(1)) else v
            },
            placeholder = { Text("Type on your PC") },
            leadingIcon = { Ic(Ico.Keyboard, 20.dp) },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
            keyboardActions = KeyboardActions(onSend = {
                Core.sendInput(Input.Key(Key.Enter, 0u))
                field = TextFieldValue(" ", TextRange(1))
            }),
            singleLine = true,
            shape = MaterialTheme.shapes.large,
            modifier = Modifier.fillMaxWidth().padding(16.dp),
        )
        Spacer(Modifier.height(4.dp))
    }
}

private const val TAP_SLOP = 12f
private const val TAP_MS = 220L

private suspend fun androidx.compose.ui.input.pointer.PointerInputScope.trackpad(tick: () -> Unit) {
    var lastTapUp = 0L
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false)
        val start = down.uptimeMillis
        var maxPointers = 1
        var travel = 0f
        var dragging = false
        // Tap then touch again quickly = hold the button (drag & drop).
        val holding = start - lastTapUp < 280
        if (holding) Core.sendInput(Input.Press(Button.LEFT, true))
        var scrollAcc = Offset.Zero
        while (true) {
            val ev = awaitPointerEvent(PointerEventPass.Main)
            val pressed = ev.changes.filter { it.pressed }
            if (pressed.isEmpty()) break
            maxPointers = maxOf(maxPointers, pressed.size)
            val d = pressed.fold(Offset.Zero) { a, c -> a + c.positionChange() } / pressed.size.toFloat()
            travel += abs(d.x) + abs(d.y)
            if (pressed.size >= 2) {
                scrollAcc += d
                // ~40 px per wheel notch; natural direction like a laptop trackpad.
                val sx = scrollAcc.x / 40f
                val sy = scrollAcc.y / 40f
                if (abs(sx) >= 0.25f || abs(sy) >= 0.25f) {
                    Core.sendInput(Input.Scroll(-sx, -sy))
                    scrollAcc = Offset.Zero
                }
            } else if (d != Offset.Zero && travel > TAP_SLOP / 2) {
                dragging = true
                val speed = hypot(d.x, d.y)
                val gain = (0.9f + (speed / 18f).pow(1.4f)).coerceAtMost(4f)
                Core.sendInput(Input.Move(d.x * gain, d.y * gain))
            }
            ev.changes.forEach { it.consume() }
        }
        val dur = currentEvent.changes.firstOrNull()?.uptimeMillis?.minus(start) ?: 0
        if (holding) {
            Core.sendInput(Input.Press(Button.LEFT, false))
        } else if (!dragging && travel < TAP_SLOP && dur < TAP_MS * 2) {
            if (maxPointers >= 2) {
                Core.sendInput(Input.Click(Button.RIGHT, 1u))
            } else {
                Core.sendInput(Input.Click(Button.LEFT, 1u))
                lastTapUp = currentEvent.changes.firstOrNull()?.uptimeMillis ?: 0
            }
            tick()
        }
    }
}
