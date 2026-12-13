package com.sukirya.phi

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import androidx.core.content.ContextCompat

/** Process-local ownership, independent of the WebView and Activity visibility. */
internal object AgentWork {
  private var pending = 0
  private val runs = mutableSetOf<String>()
  private var requested = false
  private lateinit var context: Context
  lateinit var channelLabel: String
    private set
  lateinit var notificationText: String
    private set
  lateinit var stopLabel: String
    private set

  @Synchronized
  fun prepare(context: Context, channel: String, text: String, stop: String) {
    this.context = context.applicationContext
    channelLabel = channel
    notificationText = text
    stopLabel = stop
    // Called before scheduling a user turn, while the Activity is visible.
    // A denied foreground-service start must fail the command, not pretend
    // that the task is protected. No turn or tool has been started yet.
    if (!requested) {
      ContextCompat.startForegroundService(this.context, Intent(this.context, AgentRunService::class.java))
      requested = true
    }
    pending += 1
    Log.i("PhiAgentWork", "prepared pending=$pending runs=${runs.size}")
  }

  @Synchronized
  fun release() {
    check(pending > 0)
    pending -= 1
    stopIfIdle()
  }

  @Synchronized
  fun setRun(id: String, active: Boolean) {
    if (active) runs.add(id) else runs.remove(id)
    stopIfIdle()
  }

  @Synchronized
  fun isInitialized(): Boolean = ::context.isInitialized

  @Synchronized
  fun isActive(): Boolean = pending > 0 || runs.isNotEmpty()

  @Synchronized
  fun finishStartIfIdle(service: Service, startId: Int) {
    // Serialize with prepare/setRun: a newly accepted turn must not lose its
    // notification between the idle check and stopSelfResult.
    if (!isActive()) {
      service.stopForeground(Service.STOP_FOREGROUND_REMOVE)
      service.stopSelfResult(startId)
    }
  }

  private fun stopIfIdle() {
    if (requested && !isActive()) {
      requested = false
      context.stopService(Intent(context, AgentRunService::class.java))
      Log.i("PhiAgentWork", "idle")
    }
  }
}

/** Keeps the existing Rust runtime process important; never starts a second node. */
class AgentRunService : Service() {
  private external fun cancelAgentRuns()
  private var cpuWakeLock: PowerManager.WakeLock? = null
  private var wifiLock: WifiManager.WifiLock? = null

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    // A stale notification PendingIntent may launch a fresh process. Never
    // initialize a node or invoke JNI to resurrect work from that intent.
    if (!AgentWork.isInitialized()) {
      stopSelfResult(startId)
      return START_NOT_STICKY
    }
    val manager = getSystemService(NotificationManager::class.java)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      manager.createNotificationChannel(
        NotificationChannel(CHANNEL, AgentWork.channelLabel, NotificationManager.IMPORTANCE_LOW)
      )
    }
    val open = PendingIntent.getActivity(
      this, 0, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
      PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
    )
    val stop = PendingIntent.getService(
      this, 1, Intent(this, AgentRunService::class.java).setAction(STOP),
      PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
    )
    val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      Notification.Builder(this, CHANNEL)
    } else {
      @Suppress("DEPRECATION")
      Notification.Builder(this)
    }
    val notification = builder
      .setSmallIcon(R.drawable.ic_agent_work)
      .setContentTitle(getString(R.string.app_name))
      .setContentText(AgentWork.notificationText)
      .setContentIntent(open)
      .setOngoing(true)
      .setOnlyAlertOnce(true)
      .addAction(Notification.Action.Builder(null, AgentWork.stopLabel, stop).build())
      .build()
    if (Build.VERSION.SDK_INT >= 34) {
      startForeground(NOTIFICATION, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
    } else {
      startForeground(NOTIFICATION, notification)
    }
    if (AgentWork.isActive()) {
      acquireLocks()
    }
    // A queued start can arrive after the final run (or a failed send) ended.
    // Promote first to satisfy Android's startForegroundService contract.
    if (intent?.action == STOP && AgentWork.isActive()) {
      Thread({ cancelAgentRuns() }, "phi-notification-stop").start()
    }
    AgentWork.finishStartIfIdle(this, startId)
    return START_NOT_STICKY
  }

  private fun acquireLocks() {
    if (cpuWakeLock?.isHeld != true) {
      val powerManager = getSystemService(Context.POWER_SERVICE) as PowerManager
      cpuWakeLock = powerManager.newWakeLock(
        PowerManager.PARTIAL_WAKE_LOCK,
        "phi-agent:AgentRun"
      ).apply {
        setReferenceCounted(false)
        acquire()
      }
      Log.i("PhiAgentWork", "CPU wake lock acquired")
    }
    if (wifiLock?.isHeld != true) {
      val wifiManager = applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
      if (wifiManager != null) {
        val mode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
          WifiManager.WIFI_MODE_FULL_LOW_LATENCY
        } else {
          @Suppress("DEPRECATION")
          WifiManager.WIFI_MODE_FULL_HIGH_PERF
        }
        wifiLock = wifiManager.createWifiLock(mode, "phi-agent:AgentWifi").apply {
          setReferenceCounted(false)
          acquire()
        }
        Log.i("PhiAgentWork", "Wi-Fi lock acquired")
      }
    }
  }

  override fun onDestroy() {
    wifiLock?.let { lock ->
      if (lock.isHeld) lock.release()
      Log.i("PhiAgentWork", "Wi-Fi lock released")
    }
    wifiLock = null
    cpuWakeLock?.let { wakeLock ->
      if (wakeLock.isHeld) wakeLock.release()
      Log.i("PhiAgentWork", "CPU wake lock released")
    }
    cpuWakeLock = null
    super.onDestroy()
  }

  companion object {
    private const val CHANNEL = "agent-work"
    private const val NOTIFICATION = 1001
    private const val STOP = "com.sukirya.phi.STOP_AGENT_RUNS"
  }
}
