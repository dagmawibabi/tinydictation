package app.tinydictation

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import java.io.File
import java.io.IOException
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread
import kotlin.math.abs

sealed interface Model {
    data class Missing(val bytes: Long, val error: String? = null) : Model
    data class Downloading(val progress: Float) : Model
    data object Loading : Model
    data class Ready(val loadMs: Long, val disk: Long, val threads: Int) : Model
}

enum class Phase { Idle, Listening, Thinking }

sealed interface Heard {
    /** The text so far, for the test box. */
    data class Partial(val text: String) : Heard
    /** [waitMs]: from letting go to the final text. */
    data class Done(val text: String, val fromApp: Boolean, val seconds: Float, val waitMs: Long) : Heard
    data class Failed(val error: String) : Heard
}

/** Owns the model: records, recognizes, and types while you speak. Called from the main thread; works on its own. */
object Dictation {
    /** Recording stops by itself after this long. */
    private const val LONGEST = 600 * RATE
    /** Kept after letting go: people do that on the last syllable. */
    private const val TAIL_MS = 150L
    private val unspaced = setOf("zh", "ja", "yue", "th", "lo", "km", "my")

    private lateinit var context: Context
    lateinit var catalog: Catalog
        private set
    private val main = Handler(Looper.getMainLooper())
    private val worker = Executors.newSingleThreadExecutor { Thread(it, "dictation") }

    private val modelState = MutableStateFlow<Model>(Model.Loading)
    val model: StateFlow<Model> = modelState
    private val deletedState = MutableStateFlow(0)
    /** Goes up each time a model has been deleted. */
    val deleted: StateFlow<Int> = deletedState
    private val phaseState = MutableStateFlow(Phase.Idle)
    val phase: StateFlow<Phase> = phaseState
    private val heardFlow = MutableSharedFlow<Heard>(extraBufferCapacity = 16, onBufferOverflow = BufferOverflow.DROP_OLDEST)
    val heard: SharedFlow<Heard> = heardFlow

    @Volatile private var microphone: Microphone? = null
    val level get() = microphone?.level ?: 0f

    /** Words have been recognized in this recording. */
    @Volatile var spoken = false
        private set
    @Volatile private var released = 0L

    // the worker's own
    private var loaded: Pack? = null
    private var models = 0L

    private val users = mutableSetOf<Any>()

    fun open(c: Context) {
        context = c
        catalog = Catalog(c)
    }

    fun allowed() = context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED

    /** The model takes over 100 MB of memory, so it is there only while something may need it. */
    fun need(who: Any, yes: Boolean) {
        val before = users.isNotEmpty()
        if (yes) users += who else users -= who
        if (before != users.isNotEmpty()) load()
    }

    /** Loads the model of the language in the settings, if it is here; or frees it, if nobody needs it. */
    fun load() {
        val language = catalog.language(Settings.now.language)
        val needed = users.isNotEmpty()
        released = released.takeIf { it > 0 } ?: SystemClock.elapsedRealtime() // a recording is finished first
        worker.execute { load(language.pack.takeIf { needed }) }
    }

    private fun load(pack: Pack?) {
        if (modelState.value is Model.Downloading || pack != null && loaded == pack) return
        if (models != 0L) Engine.free(models) // before loading the next: never two in memory
        models = 0
        loaded = null
        modelState.value = Model.Loading
        if (pack == null) return
        val bytes = catalog.downloadSize(pack)
        if (bytes > 0) {
            modelState.value = Model.Missing(bytes)
            return
        }
        try {
            val t = SystemClock.elapsedRealtime()
            val (asr, vad) = catalog.files(pack)
            val threads = (Runtime.getRuntime().availableProcessors() / 2).coerceIn(1, 4)
            models = Engine.load(asr.path, vad.path, threads)
            loaded = pack
            modelState.value = Model.Ready(SystemClock.elapsedRealtime() - t, asr.length() + vad.length(), threads)
        } catch (e: IOException) {
            catalog.forget(pack) // as the library advises: a file it cannot read is fetched again
            modelState.value = Model.Missing(catalog.downloadSize(pack), "The model could not be loaded (${e.message}).")
        }
    }

    /** Deletes a downloaded model, once a recording that uses it is finished. */
    fun delete(pack: Pack) {
        val current = catalog.language(Settings.now.language).pack == pack
        val needed = users.isNotEmpty()
        worker.execute {
            if (loaded == pack) load(null)
            catalog.delete(pack)
            if (current) load(pack.takeIf { needed }) // says that it is missing now
            deletedState.value++
        }
    }

    fun download() {
        if (modelState.value !is Model.Missing) return
        val pack = catalog.language(Settings.now.language).pack
        modelState.value = Model.Downloading(0f)
        thread(name = "download") {
            var shown = 0f
            val error = try {
                catalog.download(pack) {
                    if (it - shown >= 0.01f) {
                        shown = it
                        modelState.value = Model.Downloading(it)
                    }
                }
                null
            } catch (e: IOException) {
                "The download stopped: ${e.message}. Check your connection and try again."
            }
            main.post {
                modelState.value = if (error == null) Model.Loading else Model.Missing(catalog.downloadSize(pack), error)
                if (error == null || catalog.language(Settings.now.language).pack != pack) load()
            }
        }
    }

    /** [typer]: where the words go; null: the app's own test box. */
    fun start(typer: Typer?) {
        if (phaseState.value != Phase.Idle || modelState.value !is Model.Ready) return
        released = 0
        spoken = false
        phaseState.value = Phase.Listening
        val s = Settings.now
        worker.execute {
            val out = try {
                dictate(typer, s)
            } catch (e: IOException) {
                Heard.Failed(e.message ?: "Something went wrong.")
            }
            microphone?.close()
            microphone = null
            heardFlow.tryEmit(out)
            phaseState.value = Phase.Idle
            if (out is Heard.Failed && typer != null) main.post { ButtonService.now?.say(out.error) }
        }
    }

    fun stop() {
        if (released == 0L) released = SystemClock.elapsedRealtime()
    }

    private fun dictate(typer: Typer?, s: Settings): Heard {
        if (models == 0L) throw IOException("The model is not loaded.")
        val mic = Microphone(context, s.microphone).also { microphone = it }
        val session = Engine.open(models, catalog.language(s.language).code)
        var samples = 0
        var peak = 0f
        try {
            while (true) {
                val parts = mutableListOf<FloatArray>()
                mic.audio.poll(20, TimeUnit.MILLISECONDS)?.let(parts::add)
                mic.audio.drainTo(parts)
                if (mic.failed) throw IOException("The microphone stopped.")
                if (parts.isNotEmpty()) {
                    val a = FloatArray(parts.sumOf { it.size })
                    var at = 0
                    for (p in parts) {
                        p.copyInto(a, at)
                        at += p.size
                    }
                    samples += a.size
                    for (x in a) peak = maxOf(peak, abs(x))
                    Engine.push(session, a, a.size)?.let { text ->
                        spoken = spoken || text.isNotEmpty()
                        if (typer == null) heardFlow.tryEmit(Heard.Partial(text)) else if (!typer.set(text, false)) throw IOException(REFUSED)
                    }
                }
                if (samples > LONGEST) stop()
                if (released > 0 && SystemClock.elapsedRealtime() - released >= TAIL_MS) break
            }
            mic.close()
            phaseState.value = Phase.Thinking
            val text = Engine.finish(session).orEmpty()
            if (text.isEmpty() && samples > RATE / 2 && peak < 1e-4f) throw IOException("The microphone is silent. Check that it isn't blocked or in use by a call.")
            if (typer != null) {
                // ready for the next sentence, in scripts that put spaces between words
                val spaced = !s.enter && text.isNotEmpty() && s.language.substringBefore('-') !in unspaced
                if (!typer.set(if (spaced) "$text " else text, true)) throw IOException(REFUSED)
                if (s.enter) typer.enter(s.ctrlEnter)
            }
            val wait = SystemClock.elapsedRealtime() - released
            if (BuildConfig.DEBUG) Log.d("TinyDictation", "${samples / RATE.toFloat()} s of speech, finished in $wait ms: $text")
            return Heard.Done(text, typer == null, samples / RATE.toFloat(), wait)
        } finally {
            Engine.close(session)
        }
    }

    private const val REFUSED = "This app did not let TinyDictation type there."
}
