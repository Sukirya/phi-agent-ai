package com.sukirya.phi

import android.content.Context
import java.lang.ref.WeakReference

/** JNI bridge loaded through the application's class loader, never FindClass. */
object AgentBridge {
  private var activity = WeakReference<MainActivity>(null)

  @Synchronized
  fun attach(value: MainActivity) {
    activity = WeakReference(value)
  }

  @Synchronized
  fun detach(value: MainActivity) {
    if (activity.get() === value) activity.clear()
  }

  @JvmStatic
  @Synchronized
  fun recentPhotos(request: Boolean): String {
    val current = activity.get() ?: return "{\"authorized\":false,\"photos\":[]}"
    return RecentPhotos.read(current, request)
  }

  @JvmStatic
  fun exportImage(bytes: ByteArray, mime: String, destination: String) {
    val current = synchronized(this) { checkNotNull(activity.get()) }
    if (destination.isNotEmpty()) {
      val uri = android.net.Uri.parse(destination)
      require(uri.scheme == "content")
      checkNotNull(current.contentResolver.openOutputStream(uri, "wt")).use { it.write(bytes) }
      return
    }
    val ext = android.webkit.MimeTypeMap.getSingleton().getExtensionFromMimeType(mime) ?: "img"
    val dir = java.io.File(current.cacheDir, "shared-images").apply { mkdirs() }
    val expired = System.currentTimeMillis() - 86_400_000L
    dir.listFiles()?.filter { it.lastModified() < expired }?.forEach { it.delete() }
    val file = java.io.File.createTempFile("phi-", ".$ext", dir)
    file.writeBytes(bytes)
    val uri = androidx.core.content.FileProvider.getUriForFile(current, "${current.packageName}.fileprovider", file)
    val send = android.content.Intent(android.content.Intent.ACTION_SEND).apply {
      type = mime
      putExtra(android.content.Intent.EXTRA_STREAM, uri)
      clipData = android.content.ClipData.newUri(current.contentResolver, file.name, uri)
      addFlags(android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }
    current.startActivity(android.content.Intent.createChooser(send, null))
  }

  @JvmStatic
  @Synchronized
  fun backgroundAgentApp() {
    checkNotNull(activity.get()) { "No active Android Activity" }.backgroundAgentApp()
  }

  @JvmStatic
  @Synchronized
  fun prepareAgentWork(context: Context, channel: String, text: String, stop: String) {
    AgentWork.prepare(context, channel, text, stop)
    // Notification permission is best effort; it must not leak the reservation.
    try {
      activity.get()?.requestAgentNotifications()
    } catch (error: RuntimeException) {
      android.util.Log.w("PhiAgentWork", "notification permission request failed", error)
    }
  }

  @JvmStatic
  fun releaseAgentWork() {
    AgentWork.release()
  }

  @JvmStatic
  fun setAgentRun(id: String, active: Boolean) {
    AgentWork.setRun(id, active)
  }
}
