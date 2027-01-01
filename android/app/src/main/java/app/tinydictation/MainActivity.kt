package app.tinydictation

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.ComponentName
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import kotlinx.coroutines.flow.MutableStateFlow

class MainActivity : ComponentActivity() {
    val allowed = MutableStateFlow(false)
    /** Turned on under Accessibility, which is not yet running: after an update Android at times fails to start it. */
    val enabled = MutableStateFlow(false)
    private var asked = false
    private val ask = registerForActivityResult(ActivityResultContracts.RequestPermission()) { yes ->
        allowed.value = yes
        // Android stops asking after two refusals: then only its settings page can change it
        if (!yes && asked && !shouldShowRequestPermissionRationale(Manifest.permission.RECORD_AUDIO)) {
            startActivity(Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
        }
        asked = true
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            val s by Settings.flow.collectAsState()
            val dark = if (s.theme.isEmpty()) isSystemInDarkTheme() else s.theme == "dark"
            LaunchedEffect(dark) {
                val style = SystemBarStyle.auto(0, 0) { dark }
                enableEdgeToEdge(style, style)
            }
            Screen(this, s, dark)
        }
    }

    override fun onStart() {
        super.onStart()
        allowed.value = Dictation.allowed()
        val on = android.provider.Settings.Secure.getString(contentResolver, android.provider.Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES).orEmpty()
        enabled.value = on.split(':').any { ComponentName.unflattenFromString(it) == ComponentName(this, ButtonService::class.java) }
        Dictation.need(this, true)
    }

    override fun onStop() {
        super.onStop()
        if (Dictation.phase.value != Phase.Idle && ButtonService.now == null) Dictation.stop()
        Dictation.need(this, false)
    }

    fun askForMicrophone() = ask.launch(Manifest.permission.RECORD_AUDIO)

    fun openAccessibility() {
        val name = ComponentName(this, ButtonService::class.java).flattenToString()
        try {
            // straight to our own page, where the phone has one
            startActivity(Intent("android.settings.ACCESSIBILITY_DETAILS_SETTINGS").putExtra(Intent.EXTRA_COMPONENT_NAME, name))
        } catch (_: Exception) {
            startActivity(Intent(android.provider.Settings.ACTION_ACCESSIBILITY_SETTINGS))
        }
    }

    fun openAppInfo() = startActivity(Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))

    fun openLink(url: String) {
        try {
            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
        } catch (_: ActivityNotFoundException) {
        }
    }
}
