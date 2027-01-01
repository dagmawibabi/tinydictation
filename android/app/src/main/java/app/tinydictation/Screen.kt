package app.tinydictation

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import java.util.Locale
import kotlin.math.roundToInt

private fun mb(bytes: Long) = String.format(Locale.US, "%.1f MB", bytes / 1048576f)
private fun Float.to(digits: Int) = String.format(Locale.US, "%.${digits}f", this)

/** The desktop app's window (ui/), for a phone. */
@Composable
fun Screen(activity: MainActivity, s: Settings, dark: Boolean) = CompositionLocalProvider(LocalColors provides Colors(dark)) {
    val c = LocalColors.current
    val model by Dictation.model.collectAsState()
    val allowed by activity.allowed.collectAsState()
    val connected by ButtonService.connected.collectAsState()
    val enabled by activity.enabled.collectAsState()
    var stuck by remember { mutableStateOf(false) }
    LaunchedEffect(connected, enabled) {
        stuck = false
        delay(2500) // it takes a moment to start
        stuck = enabled && !connected
    }

    Box(Modifier.fillMaxSize().background(c.bg), contentAlignment = Alignment.TopCenter) {
        Column(Modifier.verticalScroll(rememberScrollState()).safeDrawingPadding().widthIn(max = 480.dp).padding(start = 24.dp, end = 24.dp, top = 12.dp, bottom = 24.dp)) {
            Box(
                Modifier.align(Alignment.End).offset(x = 12.dp).size(40.dp).clip(RoundedCornerShape(6.dp))
                    .clickable(role = Role.Button) {
                        val to = if (dark) "light" else "dark"
                        // back in step with the phone: keep following it
                        Settings.save { copy(theme = if ((to == "dark") == Settings.systemDark(activity)) "" else to) }
                    }
                    .semantics { contentDescription = "Switch to ${if (dark) "light" else "dark"} theme" },
                contentAlignment = Alignment.Center,
            ) {
                Canvas(Modifier.size(18.dp)) {
                    val w = 1.6.dp.toPx()
                    drawCircle(c.soft, size.width / 2 - w / 2, style = Stroke(w))
                    drawArc(c.soft, -90f, 180f, true, Offset(w / 2, w / 2), Size(size.width - w, size.height - w))
                }
            }
            Row(Modifier.semantics(true) { heading(); contentDescription = "${if (s.toggle) "Tap" else "Hold"} the floating button and speak" }, verticalAlignment = Alignment.CenterVertically) {
                Title(if (s.toggle) "Tap" else "Hold")
                Key()
                Title("and speak")
            }
            Label(
                if (s.toggle) "Words are typed wherever your cursor is. Tap the button again to finish." else "Words are typed wherever your cursor is. Let go to finish.",
                Modifier.padding(top = 8.dp), c.soft,
            )

            TestBox(activity, s, model, allowed)

            Column(Modifier.padding(top = 18.dp), Arrangement.spacedBy(8.dp)) {
                Switch("Floating button", s.button) { on ->
                    Settings.save { copy(button = on, tucked = false) }
                    if (on && !allowed) activity.askForMicrophone()
                }
                if (s.button && (!allowed || !connected && (!enabled || stuck))) Setup(activity, connected || enabled && !stuck, stuck)
                if (s.button) Select("Button size", listOf("small" to "Really small", "medium" to "Medium", "large" to "Large"), s.size) { Settings.save { copy(size = it) } }
                Select("Show the button", listOf(false to "When I can type", true to "All the time"), s.always) { Settings.save { copy(always = it) } }
                Select("When I press it", listOf(false to "Talk while held", true to "Start, tap again to stop"), s.toggle) { Settings.save { copy(toggle = it) } }
                Select("When I finish", listOf("" to "Just type", "enter" to "Press Enter", "ctrl" to "Press Ctrl + Enter"), if (!s.enter) "" else if (s.ctrlEnter) "ctrl" else "enter") {
                    Settings.save { copy(enter = it.isNotEmpty(), ctrlEnter = it == "ctrl") }
                }
                Select("Language", remember { Dictation.catalog.languages.map { it.code to it.name } }, s.language) {
                    Settings.save { copy(language = it) }
                    Dictation.load()
                }
                val microphones = remember { Microphone.names(activity) }
                Select("Microphone", (listOf("") + (microphones + s.microphone).filter { it.isNotEmpty() }.distinct()).map { it to it.ifEmpty { "System default" } }, s.microphone) {
                    Settings.save { copy(microphone = it) }
                }
            }
            Label("Double-tap the button to switch language. Drag it to move it, also while you speak. Push it against the side of the screen to hide it, then tap or pull the thin line to bring it back.", Modifier.padding(top = 10.dp), c.soft)

            ModelInfo(activity, s, model)
        }
    }
}

@Composable
private fun Title(text: String) = BasicText(text, style = TextStyle(color = LocalColors.current.ink, fontSize = 26.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-.26).sp), maxLines = 1)

/** The desktop app's key, with what is on the floating button. */
@Composable
private fun Key() {
    val c = LocalColors.current
    Canvas(Modifier.padding(horizontal = 10.dp).size(58.dp, 44.dp)) {
        val r = 9.dp.toPx()
        val w = 1.5.dp.toPx()
        drawRoundRect(c.ink, cornerRadius = CornerRadius(r))
        drawRoundRect(c.bg, Offset(w, w), Size(size.width - 2 * w, size.height - w - 4.dp.toPx()), CornerRadius(r - w))
        val (bar, step) = 3.2.dp.toPx() to 6.dp.toPx()
        val (x, y) = size.width / 2 to (size.height - 2.5.dp.toPx()) / 2
        for ((i, len) in listOf(5.8f, 16f, 10.2f, 21.8f).withIndex()) {
            val h = len.dp.toPx()
            drawRoundRect(c.ink, Offset(x + (i - 1.5f) * step - bar / 2, y - h / 2), Size(bar, h), CornerRadius(bar / 2))
        }
    }
}

@Composable
private fun TestBox(activity: MainActivity, s: Settings, model: Model, allowed: Boolean) {
    val c = LocalColors.current
    val phase by Dictation.phase.collectAsState()
    var text by rememberSaveable(stateSaver = TextFieldValue.Saver) { mutableStateOf(TextFieldValue()) }
    var status by rememberSaveable { mutableStateOf("") }
    // where the Record button's text goes
    var spot by remember { mutableStateOf<TextRange?>(null) }

    fun write(new: String) {
        val at = spot ?: TextRange(text.selection.min, text.selection.max)
        val end = at.end.coerceAtMost(text.text.length)
        val start = at.start.coerceAtMost(end)
        text = TextFieldValue(text.text.replaceRange(start, end, new), TextRange(start + new.length))
        spot = TextRange(start, start + new.length)
    }

    LaunchedEffect(Unit) {
        Dictation.heard.collect {
            when (it) {
                is Heard.Partial -> write(it.text)
                is Heard.Done -> {
                    status = if (it.text.isEmpty()) "No speech heard" else "${it.seconds.to(1)} s of speech, finished in ${(it.waitMs / 1000f).to(2)} s"
                    if (it.fromApp && it.text.isNotEmpty()) write(it.text + " ")
                }
                is Heard.Failed -> status = it.error
            }
            if (it !is Heard.Partial) spot = null
        }
    }

    val focus = remember { MutableInteractionSource() }
    val focused by focus.collectIsFocusedAsState()
    val shape = RoundedCornerShape(10.dp)
    Column(Modifier.padding(top = 18.dp).fillMaxWidth().clip(shape).background(c.field).border(1.dp, if (focused) c.ink else c.line, shape)) {
        val style = TextStyle(color = c.ink, fontSize = 16.sp, lineHeight = 24.sp)
        BasicTextField(
            text, { text = it }, Modifier.fillMaxWidth().height(104.dp), textStyle = style, cursorBrush = SolidColor(c.ink), interactionSource = focus,
            decorationBox = { field ->
                Box(Modifier.padding(start = 14.dp, end = 14.dp, top = 12.dp, bottom = 4.dp)) {
                    if (text.text.isEmpty()) BasicText("Try it: tap here, ${if (s.toggle) "tap" else "hold"} the floating button and say something.", style = style.copy(color = c.soft))
                    field()
                }
            },
        )
        Row(Modifier.padding(start = 14.dp, end = 8.dp, top = 6.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            val shown = when {
                phase == Phase.Listening -> "Listening"
                phase == Phase.Thinking -> "Writing"
                model is Model.Missing -> "Download the model to begin."
                else -> status
            }
            Label(shown, Modifier.weight(1f).semantics { liveRegion = LiveRegionMode.Polite }, c.soft)
            if (text.text.isNotEmpty() && phase == Phase.Idle) {
                Label("Clear", Modifier.clip(RoundedCornerShape(6.dp)).clickable(role = Role.Button) { text = TextFieldValue(); status = "" }.padding(8.dp), c.soft)
                Spacer(Modifier.width(4.dp))
            }
            val on = phase == Phase.Listening
            Action(if (on) "Stop" else "Record", enabled = model is Model.Ready && phase != Phase.Thinking, outlined = on) {
                if (on) Dictation.stop() else if (!allowed) activity.askForMicrophone() else {
                    spot = null
                    Dictation.start(null)
                }
            }
        }
    }
}

/** What Android still has to allow, one thing at a time. */
@Composable
private fun Setup(activity: MainActivity, connected: Boolean, stuck: Boolean) = when {
    stuck -> Step("Restart the button", "Android didn't start it again after an update. Turn TinyDictation off and on once in Accessibility.", "Open Accessibility") { activity.openAccessibility() }
    !connected -> Step(
        "Allow Accessibility", "This lets the button show over other apps and type at your cursor. It is used for nothing else.",
        "Open Accessibility", "Then choose TinyDictation under Installed apps",
        // for apps that don't come from a store
        "Android says it's restricted? Open App info, then the three dots and Allow restricted settings.", activity::openAppInfo,
    ) { activity.openAccessibility() }
    else -> Step("Allow the microphone", "So TinyDictation can hear you. Nothing you say leaves this phone.", "Allow microphone") { activity.askForMicrophone() }
}

@Composable
private fun Step(title: String, text: String, button: String, note: String? = null, help: String? = null, onHelp: () -> Unit = {}, onClick: () -> Unit) {
    val c = LocalColors.current
    val shape = RoundedCornerShape(16.dp)
    Column(Modifier.padding(top = 6.dp, bottom = 14.dp).fillMaxWidth().clip(shape).background(c.field).border(1.dp, c.line, shape).padding(20.dp)) {
        Label(title, Modifier.semantics { heading() }, size = 17.sp, weight = FontWeight.SemiBold)
        Label(text, Modifier.padding(top = 6.dp), c.soft)
        Box(
            Modifier.padding(top = 20.dp).fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(10.dp)).background(c.ink).clickable(role = Role.Button, onClick = onClick),
            contentAlignment = Alignment.Center,
        ) { Label(button, color = c.bg, size = 15.sp, weight = FontWeight.SemiBold) }
        if (note != null) Label(note, Modifier.padding(top = 12.dp).align(Alignment.CenterHorizontally), c.soft, size = 13.sp)
        if (help != null) BasicText(
            help, Modifier.padding(top = 8.dp).fillMaxWidth().clickable(role = Role.Button, onClick = onHelp).padding(vertical = 8.dp),
            TextStyle(color = c.soft, fontSize = 13.sp, lineHeight = 19.sp, textAlign = TextAlign.Center, textDecoration = TextDecoration.Underline),
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ModelInfo(activity: MainActivity, s: Settings, model: Model) {
    val c = LocalColors.current
    val lang = Dictation.catalog.language(s.language)
    Box(Modifier.padding(top = 20.dp).fillMaxWidth().height(1.dp).background(c.line))
    Row(Modifier.padding(top = 14.dp).fillMaxWidth().heightIn(min = 36.dp), verticalAlignment = Alignment.CenterVertically) {
        Label("TinyASR by Telegram", Modifier.weight(1f).semantics { heading() }, size = 15.sp, weight = FontWeight.SemiBold)
        if (model is Model.Missing) Action("Download ${mb(model.bytes)}") { Dictation.download() }
    }
    if (model is Model.Downloading) Box(Modifier.padding(top = 8.dp, bottom = 4.dp).fillMaxWidth().height(3.dp).clip(RoundedCornerShape(2.dp)).background(c.line)) {
        Box(Modifier.fillMaxWidth(model.progress.coerceIn(0f, 1f)).height(3.dp).background(c.ink))
    }
    if (model is Model.Missing && model.error != null) Label(model.error, Modifier.padding(vertical = 6.dp), weight = FontWeight.SemiBold)
    val state = when (model) {
        is Model.Missing -> "Not downloaded yet"
        is Model.Downloading -> "Downloading, ${(model.progress * 100).roundToInt()}%"
        Model.Loading -> "Loading"
        is Model.Ready -> "Ready, loaded in ${(model.loadMs / 1000f).to(1)} s"
    }
    val size = when (model) {
        is Model.Ready -> "${mb(model.disk)} on disk, ${model.threads} threads"
        is Model.Missing -> "${mb(model.bytes)} download"
        else -> mb(lang.pack.size) + " download"
    }
    Column(Modifier.padding(top = 6.dp), Arrangement.spacedBy(3.dp)) {
        for ((k, v) in listOf(
            "Status" to state,
            "Type" to "Zipformer, INT4, runs offline on the CPU",
            "Size" to size,
            "Error rate" to (lang.rate?.let { "$it% of ${if (lang.metric == "WER") "words" else "characters"} (FLEURS, by Telegram)" } ?: "Not published for this language"),
            "License" to "Apache 2.0",
        )) Row {
            Label(k, Modifier.width(96.dp), c.soft)
            Label(v, Modifier.weight(1f))
        }
    }
    FlowRow(Modifier.padding(top = 4.dp), Arrangement.spacedBy(16.dp)) {
        for ((name, url) in listOf(
            "Model page" to "https://huggingface.co/TelegramMessenger/TinyASR",
            "Model code" to "https://github.com/dkaraush/tinyasr",
            "TinyDictation on GitHub" to "https://github.com/dagmawibabi/tinydictation",
        )) BasicText(
            name, Modifier.clickable(role = Role.Button) { activity.openLink(url) }.padding(vertical = 8.dp),
            TextStyle(color = c.ink, fontSize = 14.sp, textDecoration = TextDecoration.Underline),
        )
    }
}
