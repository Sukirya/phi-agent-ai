package com.sukirya.phi

import android.graphics.Color
import android.os.Bundle
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.graphics.Insets
import androidx.core.view.WindowCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsAnimationCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    AgentBridge.attach(this)
    // The v1 UI is light-only. Edge-to-edge leaves the bars transparent, so the
    // icon appearance must be pinned to light regardless of the system theme.
    window.statusBarColor = Color.TRANSPARENT
    window.navigationBarColor = Color.TRANSPARENT
    WindowCompat.getInsetsController(window, window.decorView).apply {
      isAppearanceLightStatusBars = true
      isAppearanceLightNavigationBars = true
    }
  }

  // Called through AgentBridge; only the bridge is addressed by JNI name.
  fun backgroundAgentApp() {
    runOnUiThread { moveTaskToBack(true) }
  }

  fun requestAgentNotifications() {
    // Notification permission is not required to run an FGS, but without it
    // Android 13+ hides the drawer notification and its stop action. Battery
    // optimization exemption prevents OEM app freezers (e.g. OriginOS) from
    // freezing the process and severing active streaming sockets in background.
    runOnUiThread {
      val prefs = getSharedPreferences("agent-notifications", MODE_PRIVATE)
      if (android.os.Build.VERSION.SDK_INT >= 33 &&
          checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) !=
            android.content.pm.PackageManager.PERMISSION_GRANTED) {
        if (!prefs.getBoolean("asked", false)) {
          prefs.edit().putBoolean("asked", true).apply()
          requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 1002)
          return@runOnUiThread
        }
      }
      val power = getSystemService(android.os.PowerManager::class.java)
      if (power != null && !power.isIgnoringBatteryOptimizations(packageName) &&
          !prefs.getBoolean("battery_asked", false)) {
        prefs.edit().putBoolean("battery_asked", true).apply()
        try {
          val intent = android.content.Intent(
            android.provider.Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,
            android.net.Uri.parse("package:$packageName"),
          )
          startActivity(intent)
        } catch (_: Exception) { /* Some ROMs restrict direct exemption dialogs. */ }
      }
    }
  }

  override fun onDestroy() {
    AgentBridge.detach(this)
    super.onDestroy()
  }

  override fun onResume() {
    super.onResume()
    android.util.Log.i("PhiLifecycle", "resume pid=${android.os.Process.myPid()}")
  }

  override fun onStop() {
    android.util.Log.i("PhiLifecycle", "stop pid=${android.os.Process.myPid()}")
    super.onStop()
  }

  override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
    super.onRequestPermissionsResult(requestCode, permissions, grantResults)
    if (requestCode == RecentPhotos.REQUEST) {
      galleryWebView?.evaluateJavascript("window.dispatchEvent(new Event('phi-photos'));", null)
    }
  }

  private var galleryWebView: WebView? = null

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    galleryWebView = webView
    // The app is a fixed workspace, not a document: pinch zooming only
    // misaligns the shell. Accessibility text scaling is unaffected.
    webView.settings.setSupportZoom(false)
    webView.settings.builtInZoomControls = false
    webView.settings.displayZoomControls = false
    fun publishViewport(insets: WindowInsetsCompat) {
      val location = IntArray(2)
      webView.getLocationInWindow(location)
      val density = webView.resources.displayMetrics.density
      val ime = insets.getInsets(WindowInsetsCompat.Type.ime()).bottom
      val safeTop = insets.getInsets(
        WindowInsetsCompat.Type.statusBars() or WindowInsetsCompat.Type.displayCutout()
      ).top / density
      val safeBottom = insets.getInsets(WindowInsetsCompat.Type.navigationBars()).bottom / density
      val keyboard = ime > 0
      val windowHeight = if (android.os.Build.VERSION.SDK_INT >= 30)
        windowManager.currentWindowMetrics.bounds.height() else {
          val metrics = android.util.DisplayMetrics()
          @Suppress("DEPRECATION")
          windowManager.defaultDisplay.getRealMetrics(metrics)
          metrics.heightPixels
        }
      val height = ((windowHeight - location[1] - ime).coerceAtLeast(1) / density)
      val imeCss = ime / density
      if (webView.url == null) return
      webView.evaluateJavascript(
        "window.__PHI_VIEWPORT__={height:$height,ime:$imeCss,keyboard:$keyboard,safeTop:$safeTop,safeBottom:$safeBottom};" +
          "window.__phiViewportUpdate?window.__phiViewportUpdate():window.dispatchEvent(new Event('phi-viewport'));",
        null,
      )
    }
    // Forward system bar and cutout insets to WebView so env(safe-area-inset-*)
    // stays intact, while stripping IME insets so WebView does not abruptly
    // resize visualViewport against our per-frame WindowInsetsAnimation updates.
    ViewCompat.setOnApplyWindowInsetsListener(webView) { view, insets ->
      publishViewport(insets)
      val withoutIme = WindowInsetsCompat.Builder(insets)
        .setInsets(WindowInsetsCompat.Type.ime(), Insets.NONE)
        .build()
      ViewCompat.onApplyWindowInsets(view, withoutIme)
    }
    ViewCompat.setWindowInsetsAnimationCallback(webView,
      object : WindowInsetsAnimationCompat.Callback(DISPATCH_MODE_CONTINUE_ON_SUBTREE) {
        override fun onProgress(insets: WindowInsetsCompat,
          runningAnimations: MutableList<WindowInsetsAnimationCompat>): WindowInsetsCompat {
          publishViewport(insets)
          return insets
        }

        override fun onEnd(animation: WindowInsetsAnimationCompat) {
          ViewCompat.getRootWindowInsets(webView)?.let { publishViewport(it) }
        }
      })
    webView.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ ->
      ViewCompat.getRootWindowInsets(webView)?.let { publishViewport(it) }
    }
    ViewCompat.requestApplyInsets(webView)
  }
}
