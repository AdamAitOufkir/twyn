package app.tandem.android.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

// The pieces every screen is made of.

private val CardShape = RoundedCornerShape(20.dp)

@Composable
fun Title(text: String, modifier: Modifier = Modifier) =
    Text(text, modifier.semantics { heading() }, fontSize = 32.sp, lineHeight = 40.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.01).sp)

@Composable
fun Heading(text: String, modifier: Modifier = Modifier) =
    Text(text, modifier.padding(top = 26.dp, bottom = 8.dp).semantics { heading() }, color = LocalSkin.current.soft, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)

@Composable
fun Small(text: String, modifier: Modifier = Modifier, color: Color = LocalSkin.current.soft) =
    Text(text, modifier, color = color, fontSize = 14.sp, lineHeight = 19.sp)

/** A see-through card. */
@Composable
fun Panel(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    val skin = LocalSkin.current
    Column(modifier.fillMaxWidth().clip(CardShape).background(skin.card).border(1.dp, skin.border, CardShape), content = content)
}

/** One row's share of a card in a long list, where the card can't be a single item. */
@Composable
fun Modifier.panelSlice(first: Boolean, last: Boolean): Modifier {
    val skin = LocalSkin.current
    val r = 20.dp
    val top = if (first) r else 0.dp
    val bottom = if (last) r else 0.dp
    return clip(RoundedCornerShape(top, top, bottom, bottom)).background(skin.card).drawWithContent {
        drawContent()
        // The outline of a taller card; what is outside this slice is clipped away.
        val w = 1.dp.toPx()
        val up = if (first) w / 2 else -r.toPx() * 2
        val down = if (last) size.height - w / 2 else size.height + r.toPx() * 2
        drawRoundRect(skin.border, Offset(w / 2, up), Size(size.width - w, down - up), CornerRadius(r.toPx()), Stroke(w))
        if (!first) drawRect(skin.line, size = Size(size.width, w))
    }
}

@Composable
fun Line() = Box(Modifier.fillMaxWidth().height(1.dp).background(LocalSkin.current.line))

/** Lead, title and small text, then whatever goes at the end. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Item(
    title: String,
    sub: String?,
    modifier: Modifier = Modifier,
    subColor: Color = LocalSkin.current.soft,
    titleLines: Int = 1,
    lead: @Composable (() -> Unit)? = null,
    onClick: (() -> Unit)? = null,
    onLongClick: (() -> Unit)? = null,
    longLabel: String? = null,
    extra: @Composable (() -> Unit)? = null,
    trail: @Composable (RowScope.() -> Unit)? = null,
) {
    val press = if (onClick != null || onLongClick != null) {
        Modifier.combinedClickable(onClick = onClick ?: {}, onLongClick = onLongClick, onLongClickLabel = longLabel)
    } else {
        Modifier
    }
    Row(
        modifier.fillMaxWidth().then(press).heightIn(min = 68.dp).padding(horizontal = 16.dp, vertical = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        lead?.invoke()
        Column(Modifier.weight(1f)) {
            Text(title, maxLines = titleLines, overflow = TextOverflow.Ellipsis)
            if (sub != null) Small(sub, color = subColor)
            extra?.invoke()
        }
        trail?.invoke(this)
    }
}

/** The icon at the start of a list row. */
@Composable
fun Lead(g: Glyph, hue: Hue) {
    Box(Modifier.size(44.dp), contentAlignment = Alignment.Center) { Ic(g, 32.dp, Ink, LocalSkin.current.hue(hue)) }
}

/** An image preview, loaded off the main thread. Shows [fallback] until it's ready or if there is none. */
@Composable
fun Thumb(key: Any, load: () -> ImageBitmap?, fallback: @Composable () -> Unit) {
    val img by produceState<ImageBitmap?>(null, key) { value = withContext(Dispatchers.IO) { runCatching(load).getOrNull() } }
    val bmp = img
    if (bmp == null) {
        fallback()
    } else {
        Image(bmp, null, contentScale = ContentScale.Crop, modifier = Modifier.size(44.dp).clip(RoundedCornerShape(14.dp)))
    }
}

@Composable
fun Btn(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: Glyph? = null,
    primary: Boolean = false,
    enabled: Boolean = true,
    height: Dp = 52.dp,
    small: Boolean = false,
) {
    val skin = LocalSkin.current
    val shape = RoundedCornerShape(if (small) 14.dp else 16.dp)
    val ink = if (primary) OnAccent else Ink
    Row(
        modifier.alpha(if (enabled) 1f else 0.5f).heightIn(min = height).clip(shape)
            .background(if (primary) skin.accent else skin.control)
            .then(if (primary) Modifier else Modifier.border(1.dp, skin.border, shape))
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 16.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) Ic(icon, 23.dp, ink, if (primary) null else skin.accent)
        Text(
            label,
            color = ink,
            fontSize = if (small) 14.sp else 16.sp,
            fontWeight = if (primary) FontWeight.SemiBold else FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** A button that is only text. */
@Composable
fun TextBtn(label: String, onClick: () -> Unit, modifier: Modifier = Modifier, color: Color = Ink) {
    Box(
        modifier.clip(RoundedCornerShape(14.dp)).clickable(role = Role.Button, onClick = onClick).heightIn(min = 48.dp).padding(horizontal = 12.dp),
        contentAlignment = Alignment.Center,
    ) { Text(label, color = color, fontSize = 15.sp) }
}

@Composable
fun IconBtn(g: Glyph, label: String, onClick: () -> Unit) {
    val skin = LocalSkin.current
    Box(
        Modifier.offset(x = 8.dp).size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onClick)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) { Ic(g, 22.dp, skin.soft, skin.accent) }
}

@Composable
fun Toggle(on: Boolean, label: String, onChange: (Boolean) -> Unit) {
    val skin = LocalSkin.current
    val fill by animateColorAsState(if (on) skin.accent else skin.accent.copy(alpha = 0f), tween(140), label = "fill")
    val edge by animateColorAsState(if (on) skin.accent else Color(0xFFB8B8BF), tween(140), label = "edge")
    val knob by animateColorAsState(if (on) Color(0xFF10151C) else Color(0xFFD0D0D5), tween(140), label = "knob")
    val dot by animateDpAsState(if (on) 20.dp else 14.dp, tween(140), label = "dot")
    val x by animateDpAsState(if (on) 26.dp else 7.dp, tween(160), label = "x")
    Box(
        Modifier.toggleable(on, role = Role.Switch, interactionSource = null, indication = null, onValueChange = onChange)
            .semantics { contentDescription = label }.defaultMinSize(minWidth = 50.dp, minHeight = 48.dp),
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.size(50.dp, 28.dp).clip(CircleShape).background(fill).border(2.dp, edge, CircleShape), contentAlignment = Alignment.CenterStart) {
            Box(Modifier.offset(x = x).size(dot).clip(CircleShape).background(knob))
        }
    }
}

@Composable
fun Chip(label: String, on: Boolean, onClick: () -> Unit) {
    val skin = LocalSkin.current
    Box(
        Modifier.height(40.dp).clip(CircleShape).background(if (on) skin.accent else skin.control)
            .then(if (on) Modifier else Modifier.border(1.dp, skin.border, CircleShape))
            .selectable(on, role = Role.Tab, onClick = onClick).padding(horizontal = 14.dp),
        contentAlignment = Alignment.Center,
    ) { Text(label, color = if (on) OnAccent else Ink, fontSize = 14.sp, fontWeight = if (on) FontWeight.SemiBold else FontWeight.Normal) }
}

/** The text box. [hint] shows while it is [empty] (the touchpad keeps a hidden character in it). */
@Composable
fun Field(
    value: TextFieldValue,
    onChange: (TextFieldValue) -> Unit,
    hint: String,
    icon: Glyph?,
    modifier: Modifier = Modifier,
    empty: Boolean = value.text.isEmpty(),
    keyboard: KeyboardOptions = KeyboardOptions.Default,
    actions: KeyboardActions = KeyboardActions.Default,
) {
    val skin = LocalSkin.current
    val shape = RoundedCornerShape(16.dp)
    BasicTextField(
        value,
        onChange,
        modifier.fillMaxWidth().semantics { contentDescription = hint },
        singleLine = true,
        textStyle = TextStyle(color = Ink, fontSize = 16.sp),
        cursorBrush = SolidColor(skin.accent),
        keyboardOptions = keyboard,
        keyboardActions = actions,
    ) { inner ->
        Row(
            Modifier.heightIn(min = 52.dp).clip(shape).background(skin.field).border(1.dp, skin.border, shape).padding(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (icon != null) Ic(icon, 24.dp, skin.soft, skin.accent, if (icon === Ico.Search) Look.Line else Look.Soft)
            Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                if (empty) Text(hint, color = skin.soft, maxLines = 1, overflow = TextOverflow.Ellipsis)
                inner()
            }
        }
    }
}
