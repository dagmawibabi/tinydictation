package app.tinydictation

import android.annotation.SuppressLint
import android.content.Context
import android.media.AudioDeviceInfo
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.MediaRecorder
import java.io.Closeable
import java.io.File
import java.io.IOException
import java.util.concurrent.LinkedBlockingQueue
import kotlin.concurrent.thread
import kotlin.math.sqrt

const val RATE = 16_000

/** Records 16 kHz mono from creation until it is closed. */
@SuppressLint("MissingPermission") // without it the recorder does not initialize, which is checked
class Microphone(context: Context, name: String) : Closeable {
    val audio = LinkedBlockingQueue<FloatArray>()
    /** Loudness of the last few milliseconds (RMS). */
    @Volatile var level = 0f
        private set
    @Volatile var failed = false
        private set
    @Volatile private var open = true

    // debug builds: a 16 kHz mono 16-bit WAV in place of the microphone, for tests from end to end
    private val wav = if (BuildConfig.DEBUG) File(context.getExternalFilesDir(null), "test.wav").takeIf { it.exists() } else null
    private val recorder = if (wav != null) null else AudioRecord.Builder()
        .setAudioSource(MediaRecorder.AudioSource.VOICE_RECOGNITION)
        .setAudioFormat(AudioFormat.Builder().setSampleRate(RATE).setChannelMask(AudioFormat.CHANNEL_IN_MONO).setEncoding(AudioFormat.ENCODING_PCM_FLOAT).build())
        .setBufferSizeInBytes(RATE * 4)
        .let { b ->
            try {
                b.build()
            } catch (_: UnsupportedOperationException) {
                throw IOException(BUSY)
            }
        }

    init {
        if (recorder != null) {
            if (name.isNotEmpty()) devices(context).find { it.label == name }?.let(recorder::setPreferredDevice)
            try {
                recorder.startRecording()
            } catch (_: IllegalStateException) {
            }
            if (recorder.recordingState != AudioRecord.RECORDSTATE_RECORDING) {
                recorder.release()
                throw IOException(BUSY)
            }
        }
        thread(name = "microphone", priority = Thread.MAX_PRIORITY) { if (recorder != null) record(recorder) else play(wav!!) }
    }

    private fun record(r: AudioRecord) {
        val buf = FloatArray(RATE / 50)
        while (open) {
            val n = r.read(buf, 0, buf.size, AudioRecord.READ_BLOCKING)
            if (n < 0) {
                failed = true
                break
            }
            hear(buf.copyOf(n))
        }
        r.stop()
        r.release()
    }

    private fun play(wav: File) {
        val b = wav.readBytes()
        var at = 44
        while (open) {
            hear(FloatArray(RATE / 50) { if (at + 1 < b.size) ((b[at].toInt() and 0xff or (b[at + 1].toInt() shl 8)) / 32768f).also { at += 2 } else 0f })
            Thread.sleep(20)
        }
    }

    private fun hear(a: FloatArray) {
        if (a.isEmpty()) return
        var sum = 0f
        for (x in a) sum += x * x
        level = sqrt(sum / a.size)
        audio.put(a)
    }

    override fun close() {
        open = false
    }

    companion object {
        private const val BUSY = "The microphone could not be opened. Another app may be using it."
        private val AudioDeviceInfo.label get() = productName.toString()

        /** Those someone plugs in; the phone's own is the system's choice. */
        private fun devices(c: Context) = c.getSystemService(AudioManager::class.java).getDevices(AudioManager.GET_DEVICES_INPUTS)
            .filter { it.type in listOf(AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_USB_DEVICE, AudioDeviceInfo.TYPE_USB_HEADSET) }

        fun names(c: Context) = devices(c).map { it.label }.distinct().sorted()
    }
}
