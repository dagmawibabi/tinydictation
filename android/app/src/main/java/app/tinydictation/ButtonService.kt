package app.tinydictation

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.InputMethod
import android.content.Intent
import android.content.res.Configuration
import android.text.InputType
import android.view.accessibility.AccessibilityEvent
import android.view.inputmethod.EditorInfo
import android.widget.Toast
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch

/** Shows the floating button over other apps and gives dictations their cursor. Android runs it while it is allowed to. */
class ButtonService : AccessibilityService() {
    private var scope: CoroutineScope? = null
    private var button: FloatingButton? = null
    /** There is a text field with a cursor, and it isn't for a password. */
    private var typing = false
    private val leave = Runnable {
        typing = false
        refresh()
    }

    override fun onCreateInputMethod() = object : InputMethod(this) {
        override fun onStartInput(attribute: EditorInfo, restarting: Boolean) {
            super.onStartInput(attribute, restarting)
            mainThreadHandler.removeCallbacks(leave)
            typing = attribute.inputType != InputType.TYPE_NULL && !secret(attribute.inputType)
            refresh()
        }

        override fun onFinishInput() {
            super.onFinishInput()
            mainThreadHandler.postDelayed(leave, 250) // going from one field to the next
        }
    }

    private val mainThreadHandler by lazy { android.os.Handler(mainLooper) }

    private fun secret(type: Int): Boolean {
        val v = type and InputType.TYPE_MASK_VARIATION
        return when (type and InputType.TYPE_MASK_CLASS) {
            InputType.TYPE_CLASS_TEXT -> v == InputType.TYPE_TEXT_VARIATION_PASSWORD || v == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD || v == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD
            InputType.TYPE_CLASS_NUMBER -> v == InputType.TYPE_NUMBER_VARIATION_PASSWORD
            else -> false
        }
    }

    override fun onServiceConnected() {
        now = this
        connectedState.value = true
        button = FloatingButton(this)
        scope = MainScope().also {
            it.launch { Settings.flow.collect { refresh() } }
            it.launch { Dictation.phase.collect { refresh() } }
        }
    }

    private fun refresh() {
        val s = Settings.now
        val b = button ?: return
        Dictation.need(this, s.button)
        b.show(s.button && (s.always || typing || Dictation.phase.value != Phase.Idle), Dictation.phase.value)
    }

    /** The button was pressed. False: nothing was started. */
    fun dictate(): Boolean {
        if (Dictation.model.value is Model.Loading) {
            say("The model is still loading")
            return false
        }
        if (Dictation.model.value !is Model.Ready || !Dictation.allowed()) {
            openApp() // it says what is missing
            return false
        }
        val input = inputMethod
        if (input == null || !input.currentInputStarted || input.currentInputConnection == null) {
            say("Tap where the words should go first")
            return false
        }
        if (input.currentInputEditorInfo?.let { secret(it.inputType) } == true) {
            say("Passwords are not dictated")
            return false
        }
        Dictation.start(Typer(input))
        return true
    }

    fun openApp() = startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))

    fun say(text: String) = Toast.makeText(this, text, Toast.LENGTH_LONG).show()

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        button?.place()
    }

    override fun onUnbind(intent: Intent?): Boolean {
        now = null
        connectedState.value = false
        scope?.cancel()
        button?.show(false, Phase.Idle)
        button = null
        if (Dictation.phase.value != Phase.Idle) Dictation.stop()
        Dictation.need(this, false)
        return super.onUnbind(intent)
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {}

    override fun onInterrupt() {}

    companion object {
        var now: ButtonService? = null
            private set
        private val connectedState = MutableStateFlow(false)
        /** Turned on under Accessibility, and running. */
        val connected: StateFlow<Boolean> = connectedState
    }
}
