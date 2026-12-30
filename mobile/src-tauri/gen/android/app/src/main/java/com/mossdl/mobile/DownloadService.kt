package com.mossdl.mobile

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import java.io.File

/** Keeps the app, and the download engine it started, alive while files are downloading. */
class DownloadService : Service() {
  private val handler = Handler(Looper.getMainLooper())
  private var wakeLock: PowerManager.WakeLock? = null

  private val check = object : Runnable {
    override fun run() {
      if (activeCount(this@DownloadService) == 0) stopSelf()
      else handler.postDelayed(this, 2000)
    }
  }

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val manager = getSystemService(NotificationManager::class.java)
    manager.createNotificationChannel(
      NotificationChannel("downloads", "Downloads", NotificationManager.IMPORTANCE_LOW)
    )
    val open = PendingIntent.getActivity(
      this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE
    )
    val notification = Notification.Builder(this, "downloads")
      .setContentTitle("MossDL is downloading")
      .setSmallIcon(android.R.drawable.stat_sys_download)
      .setContentIntent(open)
      .setOngoing(true)
      .build()
    startForeground(1, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
    if (wakeLock == null) {
      wakeLock = getSystemService(PowerManager::class.java)
        .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "mossdl:downloads")
        .apply { acquire(6 * 60 * 60 * 1000L) }
    }
    handler.removeCallbacks(check)
    handler.postDelayed(check, 2000)
    return START_NOT_STICKY
  }

  /** Android 15 limits this kind of service to six hours a day. */
  override fun onTimeout(startId: Int, fgsType: Int) {
    stopSelf()
  }

  override fun onDestroy() {
    handler.removeCallbacks(check)
    wakeLock?.let { if (it.isHeld) it.release() }
    super.onDestroy()
  }

  companion object {
    /** Written every second by the Rust side. */
    fun activeCount(context: Context): Int =
      try {
        File(context.applicationInfo.dataDir, "active").readText().trim().toInt()
      } catch (_: java.io.IOException) {
        0
      } catch (_: NumberFormatException) {
        0
      }
  }
}
