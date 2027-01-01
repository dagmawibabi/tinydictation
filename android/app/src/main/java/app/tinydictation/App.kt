package app.tinydictation

import android.app.Application
import android.content.Context
import android.content.SharedPreferences
import android.content.res.Configuration
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

class App : Application() {
    override fun onCreate() {
        super.onCreate()
        Settings.open(this)
        Dictation.open(this)
    }
}

data class Settings(
    /** The floating button is wanted. */
    val button: Boolean = false,
    /** Show it all the time, not only while there is something to type in. */
    val always: Boolean = false,
    /** How big the button is: "small", "medium" or "large". */
    val size: String = "medium",
    /** Tap to start and tap to stop; otherwise talk while held. */
    val toggle: Boolean = false,
    /** Press Enter after the text. */
    val enter: Boolean = false,
    /** Make that Ctrl + Enter. */
    val ctrlEnter: Boolean = false,
    val language: String = "en",
    /** Empty: the system's default. */
    val microphone: String = "",
    /** "light" or "dark"; empty: as the phone. */
    val theme: String = "",
    /** Where the button is, across and down (0 to 1), and whether it is swiped away at the nearer side. */
    val x: Float = 1f,
    val y: Float = 0.4f,
    val tucked: Boolean = false,
) {
    val left get() = x < 0.5f

    fun dark(c: Context) = if (theme.isEmpty()) systemDark(c) else theme == "dark"

    companion object {
        private lateinit var file: SharedPreferences
        private val state = MutableStateFlow(Settings())
        val flow: StateFlow<Settings> = state
        val now get() = state.value

        fun systemDark(c: Context) = c.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES

        fun open(c: Context) {
            file = c.getSharedPreferences("settings", Context.MODE_PRIVATE)
            val d = Settings()
            state.value = Settings(
                file.getBoolean("button", d.button), file.getBoolean("always", d.always), file.getString("size", null) ?: d.size, file.getBoolean("toggle", d.toggle),
                file.getBoolean("enter", d.enter), file.getBoolean("ctrlEnter", d.ctrlEnter), file.getString("language", null) ?: d.language,
                file.getString("microphone", null) ?: d.microphone, file.getString("theme", null) ?: d.theme,
                file.getFloat("x", if (file.getBoolean("left", false)) 0f else d.x), file.getFloat("y", d.y), file.getBoolean("tucked", d.tucked),
            )
        }

        /** On the main thread only. */
        fun save(change: Settings.() -> Settings) {
            val s = state.value.change()
            state.value = s
            file.edit()
                .putBoolean("button", s.button).putBoolean("always", s.always).putString("size", s.size).putBoolean("toggle", s.toggle)
                .putBoolean("enter", s.enter).putBoolean("ctrlEnter", s.ctrlEnter).putString("language", s.language)
                .putString("microphone", s.microphone).putString("theme", s.theme)
                .putFloat("x", s.x).putFloat("y", s.y).putBoolean("tucked", s.tucked)
                .apply()
        }
    }
}
