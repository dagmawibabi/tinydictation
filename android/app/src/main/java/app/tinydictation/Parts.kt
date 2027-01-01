package app.tinydictation

import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties

/** The desktop app's colours (ui/style.css). */
class Colors(dark: Boolean) {
    val bg = if (dark) Color(0xFF0B0B0B) else Color.White
    val ink = if (dark) Color(0xFFF4F4F4) else Color(0xFF0B0B0B)
    val soft = if (dark) Color(0xFFA0A0A0) else Color(0xFF616161)
    val line = if (dark) Color(0xFF2B2B2B) else Color(0xFFDEDEDE)
    val field = if (dark) Color(0xFF161616) else Color(0xFFF5F5F5)
    val pick = if (dark) Color(0xFF262626) else Color(0xFFECECEC)
}

val LocalColors = staticCompositionLocalOf { Colors(false) }

@Composable
fun Label(text: String, modifier: Modifier = Modifier, color: Color = LocalColors.current.ink, size: TextUnit = 14.sp, weight: FontWeight = FontWeight.Normal, lines: Int = Int.MAX_VALUE) =
    BasicText(text, modifier, TextStyle(color = color, fontSize = size, fontWeight = weight, lineHeight = size * 1.45f, fontFeatureSettings = "tnum"), maxLines = lines, overflow = TextOverflow.Ellipsis)

/** Black on white, or the other way round; [outlined]: something is going on that it stops. */
@Composable
fun Action(text: String, modifier: Modifier = Modifier, enabled: Boolean = true, outlined: Boolean = false, onClick: () -> Unit) {
    val c = LocalColors.current
    val shape = RoundedCornerShape(6.dp)
    Box(
        modifier
            .alpha(if (enabled) 1f else .35f)
            .clip(shape)
            .then(if (outlined) Modifier.background(c.bg).border(1.5.dp, c.ink, shape) else Modifier.background(c.ink))
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 8.dp),
    ) { Label(text, color = if (outlined) c.ink else c.bg, weight = FontWeight.SemiBold) }
}

@Composable
fun SettingRow(label: String, content: @Composable () -> Unit) = Row(Modifier.fillMaxWidth().heightIn(min = 40.dp), verticalAlignment = Alignment.CenterVertically) {
    Label(label, Modifier.weight(1f).padding(end = 12.dp))
    content()
}

@Composable
fun Switch(label: String, on: Boolean, onChange: (Boolean) -> Unit) {
    val c = LocalColors.current
    val x by animateDpAsState(if (on) 23.dp else 4.5.dp, label = "switch")
    Row(
        Modifier.fillMaxWidth().heightIn(min = 40.dp)
            .toggleable(on, remember { MutableInteractionSource() }, null, role = Role.Switch, onValueChange = onChange),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Label(label, Modifier.weight(1f))
        Box(
            Modifier.size(42.dp, 24.dp).clip(CircleShape).background(if (on) c.ink else Color.Transparent).border(1.5.dp, if (on) c.ink else c.soft, CircleShape),
            contentAlignment = Alignment.CenterStart,
        ) { Box(Modifier.offset(x).size(14.dp).background(if (on) c.bg else c.soft, CircleShape)) }
    }
}

@Composable
fun <T> Select(label: String, options: List<Pair<T, String>>, value: T, onPick: (T) -> Unit) = SettingRow(label) {
    val c = LocalColors.current
    var open by remember { mutableStateOf(false) }
    var width by remember { mutableIntStateOf(0) }
    val shape = RoundedCornerShape(8.dp)
    Box(Modifier.width(194.dp).onSizeChanged { width = it.width }) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 40.dp).clip(shape).background(c.field).border(1.dp, if (open) c.ink else c.line, shape)
                .clickable(role = Role.DropdownList) { open = true }
                .semantics { contentDescription = label }
                .padding(start = 12.dp, end = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Label(options.find { it.first == value }?.second ?: options.first().second, Modifier.weight(1f).padding(end = 6.dp), lines = 1)
            Canvas(Modifier.size(9.dp, 5.dp)) {
                drawPath(Path().apply { moveTo(0f, 0f); lineTo(size.width / 2, size.height); lineTo(size.width, 0f) }, if (open) c.ink else c.soft, style = Stroke(1.5.dp.toPx(), cap = StrokeCap.Round))
            }
        }
        if (open) Popup(Below, { open = false }, PopupProperties(focusable = true)) {
            val at = options.indexOfFirst { it.first == value }.coerceAtLeast(0)
            val list = RoundedCornerShape(10.dp)
            LazyColumn(
                Modifier.width(with(LocalDensity.current) { width.toDp() }).heightIn(max = 320.dp)
                    .shadow(12.dp, list).background(c.bg, list).border(1.dp, c.line, list).padding(4.dp),
                state = rememberLazyListState((at - 2).coerceAtLeast(0)),
            ) {
                items(options) { (v, name) ->
                    Row(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(6.dp)).background(if (v == value) c.pick else Color.Transparent)
                            .clickable { open = false; onPick(v) }.padding(horizontal = 8.dp, vertical = 9.dp),
                    ) {
                        Label(name, Modifier.weight(1f), weight = if (v == value) FontWeight.SemiBold else FontWeight.Normal)
                        if (v == value) Label("\u2713")
                    }
                }
            }
        }
    }
}

/** Under the field; above it if there is more room. */
private object Below : PopupPositionProvider {
    override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize): IntOffset {
        val fits = anchorBounds.bottom + popupContentSize.height + 8 <= windowSize.height
        val y = if (fits || anchorBounds.top < popupContentSize.height) anchorBounds.bottom + 8 else anchorBounds.top - popupContentSize.height - 8
        return IntOffset(anchorBounds.left, y.coerceIn(0, maxOf(0, windowSize.height - popupContentSize.height)))
    }
}
