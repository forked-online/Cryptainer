package com.cryptainer.app

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class SecureArgs { var on: Boolean = true }

/** What needs the window. Only the Rust side calls it. See also `Background`. */
@TauriPlugin
class BridgePlugin(private val activity: Activity) : Plugin(activity) {
  override fun load(webView: WebView) {
    super.load(webView)
    Background.start(activity.applicationContext)
    if (secure) setSecure(true)
  }

  @Command
  fun pickFolder(invoke: Invoke) {
    startActivityForResult(invoke, Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), "folderPicked")
  }

  @ActivityCallback
  fun folderPicked(invoke: Invoke, result: ActivityResult) {
    val answer = JSObject()
    result.data?.data?.let { answer.put("uri", it.toString()) }
    invoke.resolve(answer)
  }

  @Command
  fun secure(invoke: Invoke) {
    val on = invoke.parseArgs(SecureArgs::class.java).on
    secure = on
    activity.runOnUiThread { setSecure(on) }
    invoke.resolve()
  }

  private fun setSecure(on: Boolean) {
    val flag = WindowManager.LayoutParams.FLAG_SECURE
    if (on) activity.window.addFlags(flag) else activity.window.clearFlags(flag)
  }

  @Command
  fun askToNotify(invoke: Invoke) {
    val permission = Manifest.permission.POST_NOTIFICATIONS
    if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(activity, permission) != PackageManager.PERMISSION_GRANTED) {
      ActivityCompat.requestPermissions(activity, arrayOf(permission), 1)
    }
    invoke.resolve()
  }

  companion object {
    // On until the settings say otherwise, so nothing shows before they load.
    private var secure = true
  }
}
