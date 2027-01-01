package app.tinydictation

import android.app.PendingIntent
import android.content.Intent
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService

/** Turns the floating button on and off from Quick Settings. */
class ButtonTile : TileService() {
    override fun onStartListening() = show()

    override fun onClick() {
        val on = !(Settings.now.button && ButtonService.connected.value)
        Settings.save { copy(button = on, tucked = false) }
        if (on && !(ButtonService.connected.value && Dictation.allowed())) {
            val open = Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            @Suppress("DEPRECATION", "StartActivityAndCollapseDeprecated") // the only way on Android 13
            if (Build.VERSION.SDK_INT < 34) startActivityAndCollapse(open)
            else startActivityAndCollapse(PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE))
        }
        show()
    }

    private fun show() {
        qsTile?.apply {
            state = if (Settings.now.button && ButtonService.connected.value) Tile.STATE_ACTIVE else Tile.STATE_INACTIVE
            updateTile()
        }
    }
}
