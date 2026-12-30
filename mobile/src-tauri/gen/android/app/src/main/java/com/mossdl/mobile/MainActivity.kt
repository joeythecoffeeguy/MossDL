package com.mossdl.mobile

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import java.io.File
import java.io.IOException
import java.util.zip.ZipInputStream
import kotlin.concurrent.thread

class MainActivity : TauriActivity() {
  private val handler = Handler(Looper.getMainLooper())

  // While the app is on screen, start the service as soon as a download is running, so
  // Android does not stop it when the person switches to another app.
  private val watch = object : Runnable {
    override fun run() {
      if (DownloadService.activeCount(this@MainActivity) > 0) {
        startForegroundService(Intent(this@MainActivity, DownloadService::class.java))
      }
      handler.postDelayed(this, 1000)
    }
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    val downloads = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
    File(applicationInfo.dataDir, "download_dir.txt").writeText(File(downloads, "MossDL").absolutePath)
    // A count left over from a run that was killed would keep the service alive.
    File(applicationInfo.dataDir, "active").delete()
    if (savedInstanceState == null) keepShared(intent)
    unpackPython()
    // The app is always dark, so the system bars always take light icons.
    enableEdgeToEdge(
      SystemBarStyle.dark(Color.TRANSPARENT), SystemBarStyle.dark(Color.TRANSPARENT)
    )
    super.onCreate(savedInstanceState)
    // Keep the page clear of the status bar, navigation bar and keyboard. Older system
    // browsers do not report these to CSS.
    findViewById<android.view.View>(android.R.id.content).setBackgroundColor(Color.parseColor("#101613"))
    ViewCompat.setOnApplyWindowInsetsListener(findViewById(android.R.id.content)) { view, insets ->
      val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.ime())
      view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
      WindowInsetsCompat.CONSUMED
    }
    if (Build.VERSION.SDK_INT >= 33 &&
      checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
    ) {
      requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
    }
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    keepShared(intent)
  }

  override fun onResume() {
    super.onResume()
    handler.post(watch)
  }

  override fun onPause() {
    handler.removeCallbacks(watch)
    super.onPause()
  }

  /**
   * Python reads its files from disk, so copy them out of the app once per install.
   * Rust waits for the marker file, which is written last.
   */
  private fun unpackPython() {
    val home = File(filesDir, "python")
    val marker = File(home, ".ready")
    val installed = packageManager.getPackageInfo(packageName, 0).lastUpdateTime.toString()
    if (marker.exists() && marker.readText() == installed) return
    // Removed before Rust starts, so it cannot mistake old files for these.
    marker.delete()
    thread(name = "unpack-python") {
      try {
        home.deleteRecursively()
        ZipInputStream(assets.open("python.zip")).use { zip ->
          generateSequence { zip.nextEntry }.forEach { entry ->
            val target = File(home, entry.name)
            require(target.canonicalPath.startsWith(home.canonicalPath + File.separator))
            if (entry.isDirectory) target.mkdirs()
            else {
              target.parentFile?.mkdirs()
              target.outputStream().use { zip.copyTo(it) }
            }
          }
        }
        marker.writeText(installed)
      } catch (error: IOException) {
        Log.e("MossDL", "Could not unpack Python", error)
      }
    }
  }

  /** "Share → MossDL" from another app; the interface picks the text up. */
  private fun keepShared(intent: Intent?) {
    if (intent?.action != Intent.ACTION_SEND) return
    val text = intent.getStringExtra(Intent.EXTRA_TEXT) ?: return
    File(applicationInfo.dataDir, "shared.txt").writeText(text)
  }
}
