package com.cryptainer.app

import android.Manifest
import android.app.Activity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import kotlin.concurrent.thread

@InvokeArg
class UrisArgs { lateinit var uris: Array<String> }

@InvokeArg
class OpenArgs { lateinit var uri: String; var mode: String = "r" }

@InvokeArg
class CreateArgs { lateinit var tree: String; lateinit var name: String; lateinit var mime: String }

@InvokeArg
class SecureArgs { var on: Boolean = true }

@InvokeArg
class WatchArgs { lateinit var channel: Channel }

@InvokeArg
class ServiceArgs {
  lateinit var action: String
  lateinit var title: String
  lateinit var text: String
  var percent: Int = -1
}

/** Everything Cryptainer needs from Android. Only the Rust side calls it. */
@TauriPlugin
class BridgePlugin(private val activity: Activity) : Plugin(activity) {
  // Survives the window, unlike the activity.
  private val app: Context = activity.applicationContext

  override fun load(webView: WebView) {
    super.load(webView)
    if (secure) setSecure(true)
  }

  /** Tells Rust about things that happen outside the page. */
  @Command
  fun watch(invoke: Invoke) {
    events = invoke.parseArgs(WatchArgs::class.java).channel
    if (!watching) {
      watching = true
      val receiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = tell("screenOff")
      }
      ContextCompat.registerReceiver(app, receiver, IntentFilter(Intent.ACTION_SCREEN_OFF), ContextCompat.RECEIVER_NOT_EXPORTED)
    }
    invoke.resolve()
  }

  /** Name and size of chosen files. A missing size stays missing. */
  @Command
  fun describe(invoke: Invoke) {
    val uris = invoke.parseArgs(UrisArgs::class.java).uris
    // Cloud providers can take a while to answer.
    thread {
      val files = JSArray()
      for (text in uris) {
        val file = JSObject()
        file.put("uri", text)
        try {
          val columns = arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
          app.contentResolver.query(Uri.parse(text), columns, null, null, null)?.use { c ->
            if (c.moveToFirst()) {
              if (!c.isNull(0)) file.put("name", c.getString(0))
              if (!c.isNull(1)) file.put("size", c.getLong(1))
            }
          }
        } catch (e: Exception) {
          file.put("error", e.message ?: "unreadable")
        }
        files.put(file)
      }
      invoke.resolve(JSObject().put("files", files) as JSObject)
    }
  }

  @Command
  fun open(invoke: Invoke) {
    val args = invoke.parseArgs(OpenArgs::class.java)
    // "w" alone does not empty an existing file on every version.
    val mode = if (args.mode == "w") "wt" else args.mode
    thread {
      try {
        val file = app.contentResolver.openFileDescriptor(Uri.parse(args.uri), mode)
          ?: throw IllegalStateException("The file can't be opened.")
        invoke.resolve(JSObject().put("fd", file.detachFd()) as JSObject)
      } catch (e: Exception) {
        invoke.reject(e.message ?: "The file can't be opened.")
      }
    }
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

  /** Android picks a free name itself, so nothing is ever replaced. */
  @Command
  fun createInFolder(invoke: Invoke) {
    val args = invoke.parseArgs(CreateArgs::class.java)
    thread {
      try {
        val tree = Uri.parse(args.tree)
        val folder = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
        val uri = DocumentsContract.createDocument(app.contentResolver, folder, args.mime, args.name)
          ?: throw IllegalStateException("The file can't be created there.")
        val file = app.contentResolver.openFileDescriptor(uri, "w")
          ?: throw IllegalStateException("The file can't be written.")
        val answer = JSObject()
        answer.put("fd", file.detachFd())
        answer.put("uri", uri.toString())
        invoke.resolve(answer)
      } catch (e: Exception) {
        invoke.reject(e.message ?: "The file can't be created there.")
      }
    }
  }

  @Command
  fun remove(invoke: Invoke) {
    val uri = Uri.parse(invoke.parseArgs(OpenArgs::class.java).uri)
    thread {
      try {
        DocumentsContract.deleteDocument(app.contentResolver, uri)
        invoke.resolve()
      } catch (e: Exception) {
        invoke.reject(e.message ?: "The unfinished file can't be removed.")
      }
    }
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
  fun service(invoke: Invoke) {
    val args = invoke.parseArgs(ServiceArgs::class.java)
    try {
      if (args.action == "start") askToNotify()
      JobService.handle(app, args)
      invoke.resolve()
    } catch (e: Exception) {
      // The job still runs while the app is open.
      invoke.reject(e.message ?: "Background work isn't available.")
    }
  }

  private fun askToNotify() {
    val permission = Manifest.permission.POST_NOTIFICATIONS
    if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(app, permission) != PackageManager.PERMISSION_GRANTED) {
      ActivityCompat.requestPermissions(activity, arrayOf(permission), 1)
    }
  }

  companion object {
    @Volatile private var events: Channel? = null
    private var watching = false
    // On until the settings say otherwise, so nothing shows before they load.
    private var secure = true

    fun tell(event: String) {
      events?.send(JSObject().put("event", event) as JSObject)
    }
  }
}
