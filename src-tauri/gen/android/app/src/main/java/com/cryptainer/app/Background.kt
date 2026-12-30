package com.cryptainer.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import androidx.core.content.ContextCompat
import org.json.JSONArray
import org.json.JSONObject

/**
 * What a job needs from Android. A job can outlive the window and Tauri's plugin
 * calls can't, so `android.rs` calls this directly.
 */
object Background {
  private var context: Context? = null

  /** Hands this object to Rust. */
  private external fun attach()

  /** Tells Rust about something that happened outside the page. */
  external fun tell(event: String)

  @Synchronized
  fun start(app: Context) {
    if (context != null) return
    context = app
    attach()
    val receiver = object : BroadcastReceiver() {
      override fun onReceive(context: Context, intent: Intent) = tell("screenOff")
    }
    ContextCompat.registerReceiver(app, receiver, IntentFilter(Intent.ACTION_SCREEN_OFF), ContextCompat.RECEIVER_NOT_EXPORTED)
  }

  /** Called from Rust, on its own threads. Never throws. */
  @Suppress("unused")
  fun call(name: String, args: String): String = try {
    val app = context ?: throw IllegalStateException("Android isn't ready yet.")
    val a = JSONObject(args)
    when (name) {
      "describe" -> describe(app, a.getJSONArray("uris"))
      "open" -> open(app, a.getString("uri"), a.getString("mode"))
      "createInFolder" -> createInFolder(app, a.getString("tree"), a.getString("name"), a.getString("mime"))
      "remove" -> {
        DocumentsContract.deleteDocument(app.contentResolver, Uri.parse(a.getString("uri")))
        JSONObject()
      }
      "service" -> {
        JobService.handle(app, a.getString("action"), a.getString("title"), a.getString("text"), a.getInt("percent"))
        JSONObject()
      }
      else -> throw IllegalArgumentException("Unknown call: $name")
    }.toString()
  } catch (e: Exception) {
    JSONObject().put("error", e.message ?: "Android refused.").toString()
  }

  /** Name and size of chosen files. A missing size stays missing. */
  private fun describe(app: Context, uris: JSONArray): JSONObject {
    val files = JSONArray()
    for (i in 0 until uris.length()) {
      val text = uris.getString(i)
      val file = JSONObject().put("uri", text)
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
    return JSONObject().put("files", files)
  }

  private fun open(app: Context, uri: String, mode: String): JSONObject {
    // "w" alone does not empty an existing file on every version.
    val file = app.contentResolver.openFileDescriptor(Uri.parse(uri), if (mode == "w") "wt" else mode)
      ?: throw IllegalStateException("The file can't be opened.")
    return JSONObject().put("fd", file.detachFd())
  }

  /** Android picks a free name itself, so nothing is ever replaced. */
  private fun createInFolder(app: Context, tree: String, name: String, mime: String): JSONObject {
    val root = Uri.parse(tree)
    val folder = DocumentsContract.buildDocumentUriUsingTree(root, DocumentsContract.getTreeDocumentId(root))
    val uri = DocumentsContract.createDocument(app.contentResolver, folder, mime, name)
      ?: throw IllegalStateException("The file can't be created there.")
    val file = app.contentResolver.openFileDescriptor(uri, "w")
      ?: throw IllegalStateException("The file can't be written.")
    return JSONObject().put("fd", file.detachFd()).put("uri", uri.toString())
  }
}
