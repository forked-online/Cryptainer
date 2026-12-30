package com.cryptainer.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat

/** Keeps the app alive while a job runs, with a notification that can stop it. */
class JobService : Service() {
  private var wake: PowerManager.WakeLock? = null

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    if (intent?.action == STOP) {
      Background.tell("stop")
      return START_NOT_STICKY
    }
    val shown = current
    if (shown == null) {
      stopSelf()
      return START_NOT_STICKY
    }
    val type = if (Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC else 0
    ServiceCompat.startForeground(this, RUNNING, shown, type)
    if (wake == null) {
      val power = getSystemService(Context.POWER_SERVICE) as PowerManager
      wake = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "cryptainer:job").apply { acquire(LIMIT_MS) }
    }
    // If Android ends the process the job is gone, and the next start says so.
    return START_NOT_STICKY
  }

  /** Android 15 allows six hours a day. */
  override fun onTimeout(startId: Int, type: Int) {
    Background.tell("stop")
    stopSelf()
  }

  override fun onDestroy() {
    wake?.let { if (it.isHeld) it.release() }
    wake = null
    super.onDestroy()
  }

  companion object {
    private const val STOP = "com.cryptainer.app.STOP"
    private const val RUNNING = 1
    private const val FINISHED = 2
    private const val LIMIT_MS = 6L * 60 * 60 * 1000

    @Volatile private var current: Notification? = null

    @Synchronized
    fun handle(context: Context, action: String, title: String, text: String, percent: Int) {
      val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
      if (Build.VERSION.SDK_INT >= 26) {
        manager.createNotificationChannel(NotificationChannel("progress", "Progress", NotificationManager.IMPORTANCE_LOW))
        manager.createNotificationChannel(NotificationChannel("result", "Finished", NotificationManager.IMPORTANCE_DEFAULT))
      }
      when (action) {
        "start" -> {
          manager.cancel(FINISHED)
          current = running(context, title, text, percent)
          ContextCompat.startForegroundService(context, Intent(context, JobService::class.java))
        }
        "update" -> if (current != null) {
          val next = running(context, title, text, percent)
          current = next
          manager.notify(RUNNING, next)
        }
        else -> {
          current = null
          context.stopService(Intent(context, JobService::class.java))
          manager.cancel(RUNNING)
          manager.notify(FINISHED, base(context, "result", title, text).setAutoCancel(true).build())
        }
      }
    }

    private fun base(context: Context, channel: String, title: String, text: String): NotificationCompat.Builder {
      val open = Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
      return NotificationCompat.Builder(context, channel)
        .setSmallIcon(R.drawable.ic_notification)
        .setContentTitle(title)
        .setContentText(text)
        // The container's name stays off the lock screen.
        .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
        .setContentIntent(PendingIntent.getActivity(context, 0, open, PendingIntent.FLAG_IMMUTABLE))
    }

    private fun running(context: Context, title: String, text: String, percent: Int): Notification {
      val stop = Intent(context, JobService::class.java).setAction(STOP)
      val stopIntent = PendingIntent.getService(context, 1, stop, PendingIntent.FLAG_IMMUTABLE)
      return base(context, "progress", title, text)
        .setOngoing(true)
        .setOnlyAlertOnce(true)
        .setProgress(100, maxOf(percent, 0), percent < 0)
        .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
        .addAction(0, "Stop", stopIntent)
        .build()
    }
  }
}
