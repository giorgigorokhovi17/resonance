package app.resonance.player

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.util.Log

/** Keeps active transfers running on Android releases without user-initiated transfer jobs. */
class LegacyTransferService : Service() {
  private val network by lazy { requireNotNull(getSystemService(ConnectivityManager::class.java)) }
  private val notifications by lazy { requireNotNull(getSystemService(NotificationManager::class.java)) }
  private var watchingNetwork = false
  private var allowed = false
  private val callback = object : ConnectivityManager.NetworkCallback() {
    override fun onAvailable(network: Network) = networkChanged()
    override fun onLost(network: Network) = networkChanged()
    override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) = networkChanged()
  }

  override fun onCreate() {
    super.onCreate()
    notifications.createNotificationChannel(NotificationChannel(CHANNEL, "Music transfers", NotificationManager.IMPORTANCE_LOW))
    watchingNetwork = runCatching { network.registerDefaultNetworkCallback(callback) }.isSuccess
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    startPending = false
    instance = this
    startForeground(NOTIFICATION, notification(canDownload()))
    refresh()
    return START_NOT_STICKY
  }

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onDestroy() {
    if (watchingNetwork) network.unregisterNetworkCallback(callback)
    if (instance === this) instance = null
    setSoulseekAllowed(false)
    super.onDestroy()
  }

  private fun networkChanged() {
    main.post { if (instance === this) refresh() }
  }

  private fun canDownload(): Boolean {
    if (soulseekCount == 0) return false
    val caps = network.getNetworkCapabilities(network.activeNetwork) ?: return false
    return caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) &&
      (!wifiOnly || caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED))
  }

  private fun setSoulseekAllowed(value: Boolean) {
    if (value == allowed) return
    allowed = value
    NativeBridge.setDownloadJobRunning(value)
  }

  private fun refresh() {
    val canDownload = canDownload()
    setSoulseekAllowed(canDownload)
    if (syncing || soulseekCount > 0) {
      notifications.notify(NOTIFICATION, notification(canDownload))
    } else {
      instance = null
      stopForeground(STOP_FOREGROUND_REMOVE)
      stopSelf()
    }
  }

  private fun notification(canDownload: Boolean): Notification {
    val text = when {
      syncing && canDownload -> "Syncing with your PC and downloading music…"
      syncing -> "Syncing with your PC…"
      canDownload -> "Downloading from Soulseek…"
      soulseekCount > 0 && wifiOnly -> "Waiting for Wi-Fi…"
      soulseekCount > 0 -> "Waiting for a network connection…"
      else -> "Finishing music transfers…"
    }
    val open = Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
    return Notification.Builder(this, CHANNEL)
      .setSmallIcon(R.drawable.ic_notification)
      .setContentTitle("Undertone")
      .setContentText(text)
      .setContentIntent(PendingIntent.getActivity(this, 2, open, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
      .setOngoing(true)
      .build()
  }

  companion object {
    private const val CHANNEL = "legacy_music_transfers"
    private const val NOTIFICATION = 4405
    private val main = Handler(Looper.getMainLooper())
    // Service callbacks and both NativeBridge notifications arrive on the main thread.
    private var instance: LegacyTransferService? = null
    private var startPending = false
    private var soulseekCount = 0
    private var wifiOnly = true
    private var syncing = false

    fun onQueueChanged(context: Context, count: Int, unmetered: Boolean) {
      soulseekCount = count
      wifiOnly = unmetered
      update(context)
    }

    fun onSyncChanged(context: Context, running: Boolean) {
      syncing = running
      update(context)
    }

    fun update(context: Context) {
      val service = instance
      if (service != null) {
        service.refresh()
      } else if (!startPending && (syncing || soulseekCount > 0)) {
        startPending = runCatching {
          context.startForegroundService(Intent(context, LegacyTransferService::class.java))
        }.onFailure { Log.w("Undertone", "Couldn't start the transfer service", it) }.getOrNull() != null
      }
    }
  }
}
