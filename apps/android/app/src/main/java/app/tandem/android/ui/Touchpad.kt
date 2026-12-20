package app.tandem.android.ui

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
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
    val pc = peers.firstOrNull { it.link.connected } ?: peers.lastOrNull()
    // Sentinel keeps the IME's backspace working on an "empty" field.
    var field by remember { mutableStateOf(TextFieldValue(" ", TextRange(1))) }

    TouchpadView(
        pc = pc?.name ?: "your PC",
        live = pc?.link?.connected == true,
        pad = Modifier.pointerInput(Unit) { trackpad { view.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK) } },
        onClick = { Core.sendInput(Input.Click(it, 1u)) },
        onKey = { Core.sendInput(Input.Key(it, 0u)) },
    ) { hint ->
        Field(
            field,
            onChange = { v ->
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
            hint = hint,
            icon = Ico.Keyboard,
            empty = field.text.isBlank(),
            keyboard = KeyboardOptions(imeAction = ImeAction.Send),
            actions = KeyboardActions(onSend = {
                Core.sendInput(Input.Key(Key.Enter, 0u))
                field = TextFieldValue(" ", TextRange(1))
            }),
        )
    }
}

private class PadKey(val key: Key, val label: String, val icon: Glyph? = null)

private val KEYS = listOf(
    listOf(
        PadKey(Key.Escape, "Esc"), PadKey(Key.Tab, "Tab"), PadKey(Key.Left, "Left arrow", Ico.Left),
        PadKey(Key.Up, "Up arrow", Ico.Up), PadKey(Key.Down, "Down arrow", Ico.Down), PadKey(Key.Right, "Right arrow", Ico.Right),
    ),
    listOf(
        PadKey(Key.PrevTrack, "Previous track", Ico.Prev), PadKey(Key.PlayPause, "Play or pause", Ico.Play), PadKey(Key.NextTrack, "Next track", Ico.Next),
        PadKey(Key.Mute, "Mute", Ico.Mute), PadKey(Key.VolumeDown, "Volume down", Ico.VolumeDown), PadKey(Key.VolumeUp, "Volume up", Ico.VolumeUp),
    ),
)

@Composable
fun TouchpadView(pc: String, live: Boolean, pad: Modifier, onClick: (Button) -> Unit, onKey: (Key) -> Unit, typing: @Composable (String) -> Unit) {
    val skin = LocalSkin.current
    Column(Modifier.fillMaxSize().statusBarsPadding().padding(horizontal = 20.dp)) {
        Row(Modifier.fillMaxWidth().height(60.dp), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
            Text("Touchpad", Modifier.semantics { heading() }, fontSize = 22.sp, fontWeight = FontWeight.SemiBold)
            if (live) Small(pc, color = Good) else Small("Not connected", color = Warn)
        }
        Panel(Modifier.weight(1f)) {
            Box(Modifier.weight(1f).fillMaxWidth().then(pad), contentAlignment = Alignment.BottomStart) {
                Small("Tap to click, two fingers to scroll or right-click.\nDouble-tap and hold to drag.", Modifier.padding(horizontal = 20.dp, vertical = 18.dp))
            }
            Line()
            Row(Modifier.height(64.dp)) {
                PadButton("Left", Modifier.weight(1f)) { onClick(Button.LEFT) }
                Box(Modifier.width(1.dp).fillMaxHeight().background(skin.line))
                PadButton("Right", Modifier.weight(1f)) { onClick(Button.RIGHT) }
            }
        }
        Spacer(Modifier.height(12.dp))
        KEYS.forEach { row ->
            Row(Modifier.padding(bottom = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                row.forEach { k ->
                    val shape = RoundedCornerShape(14.dp)
                    Box(
                        Modifier.weight(1f).height(48.dp).clip(shape).background(skin.control).border(1.dp, skin.border, shape)
                            .clickable(role = Role.Button) { onKey(k.key) }.semantics { contentDescription = k.label },
                        contentAlignment = Alignment.Center,
                    ) { if (k.icon != null) Ic(k.icon, 23.dp) else Text(k.label, fontSize = 14.sp) }
                }
            }
        }
        Box(Modifier.padding(top = 2.dp, bottom = 14.dp)) { typing("Type on $pc") }
    }
}

@Composable
private fun PadButton(label: String, modifier: Modifier, onClick: () -> Unit) {
    Box(modifier.fillMaxHeight().clickable(role = Role.Button, onClick = onClick), contentAlignment = Alignment.Center) { Text(label, fontSize = 15.sp) }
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
