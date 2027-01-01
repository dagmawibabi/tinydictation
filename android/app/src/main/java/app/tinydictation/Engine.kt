package app.tinydictation

import java.io.IOException

/** TinyASR, in Rust: see android/engine. Not for several threads at once. */
object Engine {
    init {
        System.loadLibrary("engine")
    }

    @JvmStatic @Throws(IOException::class) external fun load(asr: String, vad: String, threads: Int): Long
    /** Only once every dictation with these models is closed. */
    @JvmStatic external fun free(models: Long)
    @JvmStatic @Throws(IOException::class) external fun open(models: Long, language: String): Long
    /** 16 kHz mono in; the whole text so far out, or null if it is the same as before. */
    @JvmStatic external fun push(dictation: Long, audio: FloatArray, n: Int): String?
    @JvmStatic external fun finish(dictation: Long): String?
    @JvmStatic external fun close(dictation: Long)
}
