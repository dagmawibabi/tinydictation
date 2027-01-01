package app.tinydictation

import android.accessibilityservice.AccessibilityService
import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.Rect
import android.os.SystemClock
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.WindowInsets
import android.view.WindowManager
import android.view.WindowManager.LayoutParams
import android.view.animation.DecelerateInterpolator
import kotlin.math.hypot
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.roundToInt
import kotlin.math.sin

/**
 * The button, which stays wherever it is dragged, and the pill with moving bars while you speak. Pushed against a side of the screen the
 * button tucks itself away and leaves a thin line, which brings it back when it is tapped or pulled.
 */
class FloatingButton(private val service: AccessibilityService) {
    private val windows = service.getSystemService(WindowManager::class.java)
    private val density get() = service.resources.displayMetrics.density
    private fun dp(v: Float) = (v * density).roundToInt()

    private val knob = Knob()
    private val pill = Pill()
    private val knobAt = params(0)
    private var menu: LanguageMenu? = null
    private val pillAt = params(LayoutParams.FLAG_NOT_TOUCHABLE).apply { title = "TinyDictation pill" }
    private var shown = false
    private var phase = Phase.Idle
    private var slide: ValueAnimator? = null

    private fun params(flags: Int) = LayoutParams(
        0, 0, LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
        flags or LayoutParams.FLAG_NOT_FOCUSABLE or LayoutParams.FLAG_LAYOUT_NO_LIMITS or LayoutParams.FLAG_LAYOUT_IN_SCREEN,
        PixelFormat.TRANSLUCENT,
    ).apply {
        gravity = Gravity.TOP or Gravity.LEFT
        fitInsetsTypes = 0
        layoutInDisplayCutoutMode = LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
        title = "TinyDictation"
    }

    fun show(on: Boolean, p: Phase) {
        phase = p
        if (!on || p == Phase.Listening) closeMenu()
        val pillOn = on && p != Phase.Idle
        if (on && !shown) {
            aim()
            windows.addView(knob, knobAt)
        } else if (on && !knob.busy && slide == null) place() else if (!on && shown) {
            land()
            knob.reset()
            windows.removeView(knob)
        }
        shown = on
        if (pillOn && !pill.isAttachedToWindow) {
            pill.start()
            aimPill()
            windows.addView(pill, pillAt)
        } else if (!pillOn && pill.isAttachedToWindow) windows.removeView(pill)
        knob.invalidate()
    }

    /** Brings a slide to its end at once. Only a running one: ending a finished one would run it, and save its place, again. */
    private fun land() {
        slide?.end()
        slide = null
    }

    private fun closeMenu() {
        menu?.let(windows::removeView)
        menu = null
    }

    /** Over or under the button, wherever there is more room. The cursor and the keyboard stay as they are. */
    private fun openMenu() {
        closeMenu()
        val s = ButtonService.now ?: return
        val m = LanguageMenu(service, Settings.now.dark(service), {
            Settings.save { copy(language = it.code) }
            Dictation.load()
        }, s::openApp, ::closeMenu)
        val f = free()
        val (gap, edge) = dp(8f) to dp(8f)
        val over = knobAt.y - f.top - gap - edge
        val under = f.bottom - knobAt.y - knobAt.height - gap - edge
        val at = params(LayoutParams.FLAG_WATCH_OUTSIDE_TOUCH)
        at.title = "TinyDictation languages"
        at.width = dp(210f)
        m.measure(View.MeasureSpec.makeMeasureSpec(at.width, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED))
        at.height = minOf(m.measuredHeight, dp(330f), max(over, under))
        at.x = (knobAt.x + (knobAt.width - at.width) / 2).coerceIn(f.left + edge, f.right - edge - at.width)
        at.y = if (over >= under) knobAt.y - gap - at.height else knobAt.y + knobAt.height + gap
        windows.addView(m, at)
        menu = m
    }

    /** To where the settings say, after they or the screen changed. */
    fun place() {
        if (!shown) return
        land()
        val (x, y) = knobAt.x to knobAt.y
        aim()
        if (x != knobAt.x || y != knobAt.y) closeMenu() // it belongs beside the button
        move()
        knob.invalidate()
    }

    /** The part of the screen without bars and cutouts. */
    private fun free(): Rect {
        val m = windows.currentWindowMetrics
        val i = m.windowInsets.getInsetsIgnoringVisibility(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
        return Rect(m.bounds).apply { left += i.left; top += i.top; right -= i.right; bottom -= i.bottom }
    }

    /** The circle that shows, in dp. */
    private fun dot() = when (Settings.now.size) {
        "small" -> 20f
        "large" -> 42f
        else -> 28f
    }

    private fun aim() {
        val s = Settings.now
        val f = free()
        // a small circle still feels a finger around it
        val size = max(36f, dot() + 12f)
        knobAt.width = dp(if (s.tucked) 26f else size)
        knobAt.height = dp(if (s.tucked) 72f else size)
        knobAt.x = f.left + ((f.width() - knobAt.width) * (if (!s.tucked) s.x else if (s.left) 0f else 1f)).roundToInt()
        knobAt.y = f.top + ((f.height() - knobAt.height) * s.y).roundToInt()
    }

    /** The pill goes above the button, where the finger doesn't cover it; below it at the top of the screen. */
    private fun aimPill() {
        val f = free()
        val gap = dp(18f)
        pillAt.width = dp(PILL_W)
        pillAt.height = dp(PILL_H)
        pillAt.x = (knobAt.x + (knobAt.width - pillAt.width) / 2).coerceIn(f.left + dp(6f), f.right - dp(6f) - pillAt.width)
        pillAt.y = (knobAt.y - gap - pillAt.height).let { if (it >= f.top) it else knobAt.y + knobAt.height + gap }
    }

    /** Puts the button where [knobAt] says, and the pill with it. */
    private fun move() {
        windows.updateViewLayout(knob, knobAt)
        if (!pill.isAttachedToWindow) return
        aimPill()
        windows.updateViewLayout(pill, pillAt)
    }

    /** Stays where a drag left it; or goes behind the nearer edge. */
    private fun settle(tuck: Boolean) {
        val f = free()
        val room = max(1, f.width() - knobAt.width)
        val left = knobAt.x + knobAt.width / 2 < f.centerX()
        val x = if (tuck) (if (left) 0f else 1f) else ((knobAt.x - f.left).toFloat() / room).coerceIn(0f, 1f)
        val y = ((knobAt.y - f.top).toFloat() / max(1, f.height() - knobAt.height)).coerceIn(0f, 1f)
        val to = if (!tuck) f.left + (room * x).roundToInt() else if (left) f.left - knobAt.width else f.right
        land()
        slide = ValueAnimator.ofInt(knobAt.x, to).apply {
            duration = 120
            interpolator = DecelerateInterpolator()
            addUpdateListener {
                knobAt.x = it.animatedValue as Int
                if (shown) move()
            }
            addListener(object : AnimatorListenerAdapter() {
                override fun onAnimationEnd(animation: Animator) {
                    slide = null
                    Settings.save { copy(x = x, y = y, tucked = tuck) }
                }
            })
            start()
        }
    }

    private class Tones(dark: Boolean) {
        val back = if (dark) Color.rgb(11, 11, 11) else Color.WHITE
        val ink = if (dark) Color.WHITE else Color.rgb(11, 11, 11)
        val rim = if (dark) Color.rgb(77, 77, 77) else Color.rgb(184, 184, 184)
    }

    private fun tones() = Tones(Settings.now.dark(service))

    private inner class Knob : View(service) {
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val slop = ViewConfiguration.get(service).scaledTouchSlop
        private var downX = 0f
        private var downY = 0f
        private var startX = 0
        private var startY = 0
        private var dragging = false
        /** This touch has done its work. */
        private var spent = false
        /** This touch is what keeps the recording going. */
        private var talking = false
        var busy = false
            private set

        private var lastTap = 0L

        /** What one tap does, once no second one has followed. */
        private val single = Runnable {
            lastTap = 0
            if (phase != Phase.Idle) return@Runnable
            if (!Settings.now.toggle) ButtonService.now?.say("Hold the button while you speak")
            else if (ButtonService.now?.dictate() == true) performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        }

        private val hold = Runnable {
            spent = true
            if (ButtonService.now?.dictate() == true) {
                talking = true
                performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
            }
        }

        init {
            contentDescription = "Dictate"
            isHapticFeedbackEnabled = true
        }

        fun reset() {
            removeCallbacks(hold)
            removeCallbacks(single)
            lastTap = 0
            busy = false
            if (talking) Dictation.stop()
            talking = false
        }

        override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
            // or pulling the thin line would be the system's Back gesture
            systemGestureExclusionRects = listOf(Rect(0, 0, r - l, b - t))
        }

        override fun performClick(): Boolean {
            super.performClick()
            when {
                Settings.now.tucked -> Settings.save { copy(tucked = false) }
                phase == Phase.Listening && Settings.now.toggle -> Dictation.stop()
                lastTap > 0 && SystemClock.uptimeMillis() - lastTap < 2 * TWICE_MS -> {
                    removeCallbacks(single)
                    lastTap = 0
                    openMenu()
                }
                else -> {
                    lastTap = SystemClock.uptimeMillis()
                    removeCallbacks(single)
                    postDelayed(single, TWICE_MS)
                }
            }
            return true
        }

        @SuppressLint("ClickableViewAccessibility") // performClick is called for taps
        override fun onTouchEvent(e: MotionEvent): Boolean {
            val (dx, dy) = e.rawX - downX to e.rawY - downY
            when (e.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    land()
                    downX = e.rawX
                    downY = e.rawY
                    startX = knobAt.x
                    startY = knobAt.y
                    busy = true
                    dragging = false
                    spent = false
                    talking = false
                    removeCallbacks(single) // perhaps the second tap
                    if (!Settings.now.tucked && !Settings.now.toggle && phase == Phase.Idle) postDelayed(hold, HOLD_MS)
                    invalidate()
                }
                MotionEvent.ACTION_MOVE -> when {
                    // a finger is never quite still while it holds the button to speak
                    spent && !talking || !dragging && hypot(dx, dy) < (if (talking) dp(MOVE) else slop) -> {}
                    Settings.now.tucked -> {
                        removeCallbacks(hold)
                        // pulled away from its edge
                        if ((if (Settings.now.left) dx else -dx) > slop) {
                            spent = true
                            busy = false
                            Settings.save { copy(tucked = false) }
                        }
                    }
                    else -> {
                        // also while speaking: only letting go ends that
                        removeCallbacks(hold)
                        dragging = true
                        val f = free()
                        knobAt.x = (startX + dx).roundToInt().coerceIn(f.left - width / 2, f.right - width / 2)
                        knobAt.y = (startY + dy).roundToInt().coerceIn(f.top, max(f.top, f.bottom - height))
                        move()
                    }
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    removeCallbacks(hold)
                    busy = false
                    val f = free()
                    if (talking) Dictation.stop()
                    when {
                        // someone who spoke near the side did not mean to hide it
                        dragging -> settle(!(talking && Dictation.spoken) && (knobAt.x < f.left - dp(6f) || knobAt.x + width > f.right + dp(6f)))
                        // a slow tap starts to record; without a word it still is a tap
                        talking && !Dictation.spoken && e.eventTime - e.downTime < SLOW_TAP_MS -> performClick()
                        !spent && e.actionMasked == MotionEvent.ACTION_UP && hypot(dx, dy) < slop -> performClick()
                    }
                    talking = false
                    invalidate()
                }
            }
            return true
        }

        override fun onDraw(c: Canvas) {
            val t = tones()
            val (w, h) = width.toFloat() to height.toFloat()
            if (Settings.now.tucked) {
                val (bw, bh) = dp(4f).toFloat() to dp(36f).toFloat()
                val x = if (Settings.now.left) dp(2f).toFloat() else w - dp(2f) - bw
                paint.color = t.rim
                paint.alpha = 190
                c.drawRoundRect(x, (h - bh) / 2, x + bw, (h + bh) / 2, bw / 2, bw / 2, paint)
                return
            }
            val on = phase != Phase.Idle
            val r = dot() / 2 * density
            // a light touch on the screen until it is used
            val a = if (on || busy) 255 else 150
            paint.color = t.rim
            paint.alpha = a
            c.drawCircle(w / 2, h / 2, r, paint)
            paint.color = if (on) t.ink else t.back
            paint.alpha = a
            c.drawCircle(w / 2, h / 2, r - density, paint)
            paint.color = if (on) t.back else t.ink
            paint.alpha = a
            // the four bars of the logo
            val u = dot() / 28f * density
            val bar = 1.9f * u
            for ((i, len) in floatArrayOf(3.4f, 9.4f, 6f, 12.8f).withIndex()) {
                val x = w / 2 + (i - 1.5f) * 3.6f * u
                c.drawRoundRect(x - bar / 2, h / 2 - len * u / 2, x + bar / 2, h / 2 + len * u / 2, bar / 2, bar / 2, paint)
            }
        }
    }

    /** The desktop app's pill, a little smaller. */
    private inner class Pill : View(service) {
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        private var level = 0f
        private var since = 0L

        init {
            importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
        }

        fun start() {
            level = 0f
            since = SystemClock.uptimeMillis()
        }

        override fun onDraw(c: Canvas) {
            val t = tones()
            val (w, h) = width.toFloat() to height.toFloat()
            val s = h / 32f
            paint.color = t.rim
            c.drawRoundRect(0f, 0f, w, h, h / 2, h / 2, paint)
            paint.color = t.back
            c.drawRoundRect(s, s, w - s, h - s, h / 2, h / 2, paint)
            // quiet speech is around 0.01, loud 0.2
            val now = ((log10(max(Dictation.level, 1e-4f)) + 2.6f) / 1.9f).coerceIn(0f, 1f)
            level += (now - level) * if (now > level) 0.35f else 0.13f
            val time = (SystemClock.uptimeMillis() - since) / 1000f
            paint.color = t.ink
            for (i in 0 until 11) {
                val off = i - 5f
                val x = w / 2 + off * 6f * s
                var len = 2.5f
                if (phase == Phase.Listening) {
                    len += 15.5f * level * (1f - off * off / 56.25f) * (0.65f + 0.35f * sin(time * 9f + i * 1.9f))
                    paint.alpha = 255
                } else paint.alpha = (255 * (0.3f + 0.7f * max(0f, sin(time * 7f - i * 0.7f)))).roundToInt()
                c.drawRoundRect(x - 1.25f * s, h / 2 - len * s / 2, x + 1.25f * s, h / 2 + len * s / 2, 1.25f * s, 1.25f * s, paint)
            }
            postInvalidateOnAnimation()
        }
    }

    private companion object {
        const val PILL_W = 88f
        const val PILL_H = 27f
        /** The button follows a finger that speaks once it has gone this far. */
        const val MOVE = 14f
        const val HOLD_MS = 160L
        /** How long a second tap may take to come, and how long a tap may last. */
        const val TWICE_MS = 260L
        const val SLOW_TAP_MS = 320L
    }
}
