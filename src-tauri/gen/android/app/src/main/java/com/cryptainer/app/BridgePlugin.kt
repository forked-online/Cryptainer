package com.cryptainer.app

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.os.Build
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

@InvokeArg
class BackgroundArgs { lateinit var color: String }

/**
 * What needs the window. Only the Rust side calls it. See also `Background`.
 * `activity` is the first window of the process, which may have been closed and reopened
 * since: anything about the window on screen belongs in `MainActivity`.
 */
@TauriPlugin
class BridgePlugin(private val activity: Activity) : Plugin(activity) {
  override fun load(webView: WebView) {
    super.load(webView)
    Background.start(activity.applicationContext)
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
    MainActivity.secure(invoke.parseArgs(SecureArgs::class.java).on)
    invoke.resolve()
  }

  @Command
  fun background(invoke: Invoke) {
    MainActivity.paint(Color.parseColor(invoke.parseArgs(BackgroundArgs::class.java).color))
    invoke.resolve()
  }

  @Command
  fun askToNotify(invoke: Invoke) {
    val permission = Manifest.permission.POST_NOTIFICATIONS
    val activity = MainActivity.current ?: activity
    if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(activity, permission) != PackageManager.PERMISSION_GRANTED) {
      ActivityCompat.requestPermissions(activity, arrayOf(permission), 1)
    }
    invoke.resolve()
  }
}
