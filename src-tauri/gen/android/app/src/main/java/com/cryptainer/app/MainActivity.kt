package com.cryptainer.app

import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.os.Build
import android.os.Bundle
import android.util.Log
import android.view.View
import android.view.WindowManager
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.graphics.ColorUtils
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsCompat.Type
import java.util.concurrent.ExecutionException
import java.util.concurrent.FutureTask

class MainActivity : TauriActivity() {
  // Tauri's own `back-button` event only works in the first window of the process.
  private val back = object : OnBackPressedCallback(false) {
    override fun handleOnBackPressed() {
      page?.evaluateJavascript("dispatchEvent(new Event('android-back'))", null)
    }
  }
  private var page: WebView? = null
  private var surroundings = 0

  // Read by the page on another thread.
  @Volatile
  private var bars = "0 0 0 0"

  /** What the page can call, as `CryptainerWindow`. */
  private inner class Page {
    /** Whether Back goes to the page, or closes the app with Android's own animation. */
    @JavascriptInterface
    fun handleBack(on: Boolean) = runOnUiThread { back.isEnabled = on }

    /**
     * Hide this window, and any opened later, from screenshots and the recent apps list.
     * Answers what really happened. There is no time limit: giving up on a change that then
     * happens anyway would leave the page showing the wrong thing. The page's calls never
     * arrive on the UI thread, so waiting for that thread is safe.
     */
    @JavascriptInterface
    fun secure(on: Boolean): Boolean {
      val change = FutureTask {
        // A window on its way out has no say over the one that replaced it.
        if (current !== this@MainActivity) return@FutureTask false
        protect(on)
        val done = (window.attributes.flags and WindowManager.LayoutParams.FLAG_SECURE != 0) == on
        if (done) secure = on
        done
      }
      runOnUiThread(change)
      return try {
        change.get()
      } catch (e: ExecutionException) {
        Log.e("Cryptainer", "could not change screenshot protection", e)
        false
      }
    }

    /**
     * What the system's bars and the camera cover: top, right, bottom and left, in the page's
     * pixels. Web views before 136 don't tell the page about the bars themselves.
     */
    @JavascriptInterface
    fun bars(): String = bars

    /** The splash is over: show the page's colour behind it, with bar icons that stand out. */
    @JavascriptInterface
    fun paint(color: String) {
      val wanted = Color.parseColor(color)
      runOnUiThread {
        surroundings = wanted
        // Not before the page covers the window, or the new colour flashes through it.
        page?.postVisualStateCallback(0, object : WebView.VisualStateCallback() {
          override fun onComplete(id: Long) {
            if (surroundings == wanted && !isDestroyed) surround(wanted)
          }
        })
      }
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    page = webView
    webView.addJavascriptInterface(Page(), "CryptainerWindow")
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    current = this
    // Light icons over the dark splash, until `surround`.
    enableEdgeToEdge(SystemBarStyle.dark(Color.TRANSPARENT), SystemBarStyle.dark(Color.TRANSPARENT))
    // Android's splash fades its picture before it goes; the same one is already behind it.
    if (Build.VERSION.SDK_INT >= 31) splashScreen.setOnExitAnimationListener { it.remove() }
    protect(secure)
    super.onCreate(savedInstanceState)
    onBackPressedDispatcher.addCallback(this, back)
    // Shrink the page above the keyboard, or it covers the fields and buttons. Some
    // versions of the web view do this themselves, so they must not hear about it too.
    ViewCompat.setOnApplyWindowInsetsListener(findViewById<View>(android.R.id.content)) { view, insets ->
      val keyboard = insets.getInsets(Type.ime()).bottom
      view.setPadding(0, 0, 0, keyboard)
      val covered = insets.getInsets(Type.systemBars() or Type.displayCutout())
      val density = resources.displayMetrics.density
      val now = listOf(covered.top, covered.right, if (keyboard == 0) covered.bottom else 0, covered.left).joinToString(" ") { "${it / density}" }
      if (now != bars) {
        bars = now
        page?.evaluateJavascript("dispatchEvent(new Event('android-bars'))", null)
      }
      if (keyboard == 0) {
        insets
      } else {
        val bars = insets.getInsets(Type.systemBars())
        WindowInsetsCompat.Builder(insets)
          .setInsets(Type.ime(), Insets.NONE)
          .setInsets(Type.systemBars(), Insets.of(bars.left, bars.top, bars.right, 0))
          .build()
      }
    }
  }

  /** The web view is see-through, so the splash behind it shows until the page draws. */
  override fun setContentView(view: View?) {
    view?.setBackgroundColor(Color.TRANSPARENT)
    super.setContentView(view)
  }

  override fun onDestroy() {
    super.onDestroy()
    if (current === this) current = null
  }

  private fun surround(color: Int) {
    val dark = ColorUtils.calculateLuminance(color) < 0.5
    window.setBackgroundDrawable(ColorDrawable(color))
    enableEdgeToEdge(
      SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT) { dark },
      // The defaults of enableEdgeToEdge, for the three-button bar.
      SystemBarStyle.auto(Color.argb(0xe6, 0xff, 0xff, 0xff), Color.argb(0x80, 0x1b, 0x1b, 0x1b)) { dark },
    )
  }

  private fun protect(on: Boolean) {
    val flag = WindowManager.LayoutParams.FLAG_SECURE
    if (on) window.addFlags(flag) else window.clearFlags(flag)
  }

  companion object {
    @Volatile
    var current: MainActivity? = null
      private set

    // On until the settings say otherwise, so nothing shows before they load.
    @Volatile
    private var secure = true
  }
}
