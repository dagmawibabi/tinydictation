package app.tinydictation

import android.accessibilityservice.InputMethod
import android.os.SystemClock
import android.view.KeyEvent
import android.view.inputmethod.EditorInfo

/** Text that grows, and is corrected, where the cursor is while someone speaks. The keyboard and clipboard are left alone. */
class Typer(private val input: InputMethod) {
    private var field = id()
    private var typed = ""
    /** How much of [typed] must stay as it is, because the cursor has been moved since. */
    private var fixed = 0

    private fun id() = input.currentInputEditorInfo?.let { "${it.packageName}/${it.fieldId}" }

    private fun connection() = input.currentInputConnection.takeIf { input.currentInputStarted }

    /** Makes the typed text [text], going back over no more than what changed. False: there is nowhere to type. */
    fun set(text: String, last: Boolean): Boolean {
        var c = connection()
        if (c == null) {
            if (!last) return true // apps restart their fields at times: later, unless there is no later
            val t = SystemClock.elapsedRealtime()
            while (c == null && SystemClock.elapsedRealtime() - t < 1000) {
                SystemClock.sleep(20)
                c = connection()
            }
            if (c == null) return text == typed
        }
        id().let {
            if (it != field) fixed = typed.length // another field: the rest goes on there
            field = it
        }
        var (erase, add) = change(typed, text, fixed)
        if (erase > 0 && !follows(c)) {
            // erasing would now hit something else
            fixed = typed.length
            change(typed, text, fixed).let { erase = it.first; add = it.second }
        }
        if (erase > 0) c.deleteSurroundingText(erase, 0)
        if (add.isNotEmpty()) c.commitText(add, 1, null)
        typed = typed.dropLast(erase) + add
        return true
    }

    /** The cursor is still right behind our text. Apps that don't say are taken at their word. */
    private fun follows(c: InputMethod.AccessibilityInputConnection): Boolean {
        for (wait in longArrayOf(0, 60)) {
            SystemClock.sleep(wait) // some web pages take a moment to catch up
            val s = c.getSurroundingText(typed.length, 0, 0) ?: return true
            if (s.selectionStart == s.selectionEnd && s.text.subSequence(0, s.selectionStart).endsWith(typed)) return true
        }
        return false
    }

    /** Presses Enter after the text, unless there is none or the cursor may have left it: that could send something else. */
    fun enter(ctrl: Boolean) {
        val c = connection() ?: return
        if (typed.isEmpty() || fixed > 0 || id() != field || !follows(c)) return
        val options = input.currentInputEditorInfo?.imeOptions ?: 0
        val action = options and EditorInfo.IME_MASK_ACTION
        // what a keyboard's own Enter key does: the field's action ("Send", "Search") if it has one
        if (!ctrl && options and EditorInfo.IME_FLAG_NO_ENTER_ACTION == 0 && action != EditorInfo.IME_ACTION_NONE && action != EditorInfo.IME_ACTION_UNSPECIFIED) {
            c.performEditorAction(action)
            return
        }
        val t = SystemClock.uptimeMillis()
        val meta = if (ctrl) KeyEvent.META_CTRL_ON or KeyEvent.META_CTRL_LEFT_ON else 0
        for (a in intArrayOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP)) c.sendKeyEvent(KeyEvent(t, t, a, KeyEvent.KEYCODE_ENTER, 0, meta))
    }
}

/** How many chars to erase from the end of [old], and what to type then, to get [new]. The first [fixed] stay. */
fun change(old: String, new: String, fixed: Int): Pair<Int, String> {
    var same = old.commonPrefixWith(new).length // never splits a surrogate pair
    same = maxOf(same, fixed)
    return old.length - same to new.drop(same)
}
