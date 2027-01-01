package app.tinydictation

import android.content.Context
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.zip.GZIPInputStream

class Pack(val file: String, val size: Long, val sha256: String) {
    val name = file.removeSuffix(".gz")
}

class Language(val code: String, val name: String, val pack: Pack, val rate: Double?, val metric: String?)

/** Which model file each language needs, and getting it. The list is the desktop app's: src-tauri/catalog.json. */
class Catalog(private val context: Context) {
    private val revision: String
    private val vad: Pack
    val languages: List<Language>

    init {
        val json = JSONObject(context.assets.open("catalog.json").bufferedReader().use { it.readText() })
        fun pack(o: JSONObject) = Pack(o.getString("file"), o.getLong("size"), o.getString("sha256"))
        revision = json.getString("revision")
        vad = pack(json.getJSONObject("vad"))
        val packs = json.getJSONArray("packs").let { a -> List(a.length()) { pack(a.getJSONObject(it)) } }
        languages = json.getJSONArray("languages").let { a ->
            List(a.length()) {
                val l = a.getJSONObject(it)
                Language(l.getString("code"), l.getString("name"), packs[l.getInt("pack")], l.optDouble("rate").takeIf { r -> !r.isNaN() }, l.optString("metric"))
            }
        }
    }

    private val bundled = context.assets.list("models").orEmpty().toSet()
    private val models = File(context.filesDir, "models")
    // one folder per model release, so an app update never loads an older file
    private val dir = File(models, revision.take(8))

    fun language(code: String) = languages.find { it.code == code } ?: languages.first { it.code == "en" }

    private fun has(p: Pack) = File(dir, p.name).exists() || p.name in bundled

    fun downloadSize(p: Pack) = listOf(p, vad).filterNot(::has).sumOf { it.size }

    /** What deleting a downloaded model frees; 0 if it isn't here or came with the app. */
    fun deletable(p: Pack) = if (p.name in bundled) 0 else File(dir, p.name).length()

    /** The voice detector stays: it is small, and every model needs it. */
    fun delete(p: Pack) = File(dir, p.name).delete()

    /** The languages that need no download, by model. */
    fun downloaded() = languages.groupBy { it.pack }.filterKeys { downloadSize(it) == 0L }.values

    /** The recognizer and the voice detector, as files; those that came with the app are unpacked first. */
    fun files(p: Pack): List<File> {
        models.listFiles()?.filter { it != dir }?.forEach { it.deleteRecursively() }
        return listOf(p, vad).map { f ->
            File(dir, f.name).also { to ->
                if (!to.exists()) write(to) { part -> context.assets.open("models/${f.name}").use { i -> part.outputStream().use(i::copyTo) } }
            }
        }
    }

    fun forget(p: Pack) = listOf(p, vad).forEach { File(dir, it.name).delete() }

    /** Downloads, verifies and unpacks what is missing. [progress]: from 0 to 1. */
    fun download(p: Pack, progress: (Float) -> Unit) {
        val total = downloadSize(p).coerceAtLeast(1)
        var done = 0L
        for (f in listOf(vad, p).filterNot(::has)) {
            val gz = File(dir.apply { mkdirs() }, f.file)
            val hash = MessageDigest.getInstance("SHA-256")
            val c = URL("https://huggingface.co/TelegramMessenger/TinyASR/resolve/$revision/models/${f.file}").openConnection() as HttpURLConnection
            try {
                c.connectTimeout = 20_000
                c.readTimeout = 30_000
                if (c.responseCode != 200) throw IOException("the server answered ${c.responseCode}")
                c.inputStream.use { i ->
                    gz.outputStream().use { o ->
                        val buf = ByteArray(1 shl 16)
                        while (true) {
                            val n = i.read(buf)
                            if (n < 0) break
                            hash.update(buf, 0, n)
                            o.write(buf, 0, n)
                            done += n
                            progress(done.toFloat() / total)
                        }
                    }
                }
                if (hash.digest().joinToString("") { "%02x".format(it) } != f.sha256) throw IOException("the file arrived damaged")
                write(File(dir, f.name)) { part -> GZIPInputStream(gz.inputStream()).use { i -> part.outputStream().use(i::copyTo) } }
            } finally {
                c.disconnect()
                gz.delete()
            }
        }
    }

    /** All of the file or nothing of it. */
    private fun write(to: File, fill: (File) -> Unit) {
        dir.mkdirs()
        val part = File(dir, "${to.name}.part")
        fill(part)
        if (!part.renameTo(to)) throw IOException("${to.name} could not be saved")
    }
}
