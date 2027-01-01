package app.tinydictation

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.content.res.ColorStateList
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import kotlin.math.roundToInt

/** The languages that are on the phone, to switch between at the floating button. [close] is called once it has done its work. */
@SuppressLint("ViewConstructor")
class LanguageMenu(context: Context, dark: Boolean, pick: (Language) -> Unit, more: () -> Unit, private val close: () -> Unit) : ScrollView(context) {
    private val density = resources.displayMetrics.density
    private val ink = if (dark) 0xFFF4F4F4.toInt() else 0xFF0B0B0B.toInt()
    private val soft = if (dark) 0xFFA0A0A0.toInt() else 0xFF616161.toInt()
    private val line = if (dark) 0xFF2B2B2B.toInt() else 0xFFDEDEDE.toInt()
    private val picked = if (dark) 0xFF262626.toInt() else 0xFFECECEC.toInt()
    private val current: View?

    private fun dp(v: Int) = (v * density).roundToInt()

    init {
        background = GradientDrawable().apply {
            setColor(if (dark) 0xFF0B0B0B.toInt() else Color.WHITE)
            cornerRadius = dp(16).toFloat()
            setStroke(dp(1), line)
        }
        clipToOutline = true
        isVerticalScrollBarEnabled = false
        val list = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(6), dp(6), dp(6), dp(6))
        }
        addView(list)
        val now = Settings.now.language
        var chosen: View? = null
        // a line between models: switching within one is instant
        for ((i, languages) in Dictation.catalog.downloaded().withIndex()) {
            if (i > 0) list.addView(rule())
            for (l in languages) {
                val row = row(l.name, l.code == now, ink) { pick(l) }
                if (l.code == now) chosen = row
                list.addView(row)
            }
        }
        list.addView(rule())
        list.addView(row("More languages", false, soft, more))
        current = chosen
    }

    private fun rule() = View(context).apply {
        setBackgroundColor(line)
        layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(1)).apply { setMargins(dp(10), dp(6), dp(10), dp(6)) }
    }

    private fun row(name: String, on: Boolean, color: Int, act: () -> Unit) = LinearLayout(context).apply {
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = dp(44)
        setPadding(dp(12), dp(4), dp(12), dp(4))
        val shape = GradientDrawable().apply {
            cornerRadius = dp(10).toFloat()
            setColor(if (on) picked else Color.TRANSPARENT)
        }
        background = RippleDrawable(ColorStateList.valueOf(picked), shape, GradientDrawable().apply { cornerRadius = dp(10).toFloat(); setColor(Color.WHITE) })
        addView(label(name, color, on), LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        if (on) addView(label("\u2713", color, true))
        isSelected = on
        setOnClickListener {
            close()
            act()
        }
    }

    private fun label(s: String, color: Int, bold: Boolean) = TextView(context).apply {
        text = s
        textSize = 15f
        setTextColor(color)
        typeface = Typeface.create(Typeface.DEFAULT, if (bold) 600 else 400, false)
    }

    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
        super.onLayout(changed, l, t, r, b)
        if (changed && current != null) scrollTo(0, current.top - (height - current.height) / 2)
    }

    @SuppressLint("ClickableViewAccessibility") // nothing is clicked: that was outside
    override fun onTouchEvent(e: MotionEvent): Boolean {
        if (e.actionMasked == MotionEvent.ACTION_OUTSIDE) {
            close()
            return true
        }
        return super.onTouchEvent(e)
    }
}
