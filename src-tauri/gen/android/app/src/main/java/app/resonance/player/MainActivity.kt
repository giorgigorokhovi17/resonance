package app.resonance.player

import android.Manifest
import android.content.ComponentName
import android.content.ContentUris
import android.content.Intent
import android.content.pm.PackageManager
import android.database.ContentObserver
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.view.View
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.lifecycle.Lifecycle
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import java.io.File
import java.lang.ref.WeakReference

class MainActivity : TauriActivity() {
  private var controller: ListenableFuture<MediaController>? = null
  private val handler = Handler(Looper.getMainLooper())

  // The app reads audio by path with the OS's audio or storage permission.
  // The system folder picker chooses which folders to scan.
  private val askAudio = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
    if (granted) openPicker()
    else NativeBridge.answer(null, "Undertone needs access to music and audio to read your songs. Allow it in Settings → Apps → Undertone → Permissions.")
  }
  private var askedForTransferAudio = false
  private val askTransferAudio = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
    if (granted) NativeBridge.libraryChanged()
  }
  private val pickTree = registerForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
    if (uri == null) {
      NativeBridge.answer(null, null)
      return@registerForActivityResult
    }
    val path = Storage.treePath(uri)
    if (path == null) {
      NativeBridge.answer(null, "Pick a folder on the phone's storage or SD card.")
    } else {
      // Kept for reading lyrics and folder pictures, which the audio permission doesn't cover.
      runCatching { contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION) }
      NativeBridge.answer(path, null)
    }
  }

  private var pickMultiple = false
  private val pickDocs = registerForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
    val chosen = if (pickMultiple) uris else uris.take(1)
    if (chosen.isEmpty()) {
      NativeBridge.answer(null, null)
      return@registerForActivityResult
    }
    Thread {
      runCatching {
        val root = File(cacheDir, "picked")
        root.deleteRecursively()
        val dir = File(root, System.currentTimeMillis().toString()).apply { mkdirs() }
        chosen.mapIndexed { idx, uri ->
          val rawName = displayName(uri) ?: "file-$idx"
          val safe = rawName.replace(Regex("[/\\\\\\x00-\\x1f]"), "_").ifEmpty { "file-$idx" }
          val dst = File(dir, safe)
          contentResolver.openInputStream(uri)?.use { input ->
            dst.outputStream().use { out -> input.copyTo(out) }
          } ?: error("Can't read \"$safe\".")
          dst.absolutePath
        }.joinToString("\n")
      }.onSuccess { paths ->
        NativeBridge.answer(paths, null)
      }.onFailure { e ->
        NativeBridge.answer(null, e.message ?: "Couldn't read the selected file.")
      }
    }.start()
  }

  private var pendingExportSrc: String? = null
  private val trashMedia = registerForActivityResult(ActivityResultContracts.StartIntentSenderForResult()) { res ->
    if (res.resultCode == RESULT_OK) NativeBridge.answer("ok", null)
    else NativeBridge.answer(null, null)
  }
  private val createDoc = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { res ->
    val uri = if (res.resultCode == RESULT_OK) res.data?.data else null
    val src = pendingExportSrc
    pendingExportSrc = null
    if (uri == null || src == null) {
      NativeBridge.answer(null, null)
      return@registerForActivityResult
    }
    Thread {
      runCatching {
        File(src).inputStream().use { input ->
          contentResolver.openOutputStream(uri, "wt")?.use { out -> input.copyTo(out) }
            ?: error("Can't write to the chosen file.")
        }
      }.onSuccess {
        NativeBridge.answer("ok", null)
      }.onFailure { e ->
        NativeBridge.answer(null, e.message ?: "Couldn't save the file.")
      }
    }.start()
  }

  /** Songs added or removed by other apps (downloads, file managers) while the app is open. */
  private val mediaChanged = object : ContentObserver(handler) {
    private val rescan = Runnable { NativeBridge.libraryChanged() }
    override fun onChange(selfChange: Boolean) {
      handler.removeCallbacks(rescan)
      handler.postDelayed(rescan, 2000)
    }
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    NativeBridge.appContext = applicationContext
    NativeBridge.register()
    // Light icons on the app's dark background (the default theme's --c-bg, src/lib/theme.ts).
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
      navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
    )
    super.onCreate(savedInstanceState)
    window.decorView.setBackgroundColor(Color.parseColor("#07080b"))
    // Give the WebView room for the system bars and resize it above the keyboard.
    val content = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val padding = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime()
      )
      view.setPadding(padding.left, padding.top, padding.right, padding.bottom)
      WindowInsetsCompat.CONSUMED
    }
    NativeBridge.activity = WeakReference(this)
    handleSyncIntent(intent)
    NativeBridge.activityCreated()
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    setIntent(intent)
    handleSyncIntent(intent)
  }

  private fun handleSyncIntent(intent: Intent?) {
    val data = intent?.data ?: return
    if (data.scheme == "undertone" && data.host == "sync") {
      val url = data.getQueryParameter("u")
        ?: run {
          val h = data.getQueryParameter("h") ?: return
          val p = data.getQueryParameter("p") ?: "8787"
          val k = data.getQueryParameter("k") ?: return
          "http://$h:$p/?k=$k"
        }
      NativeBridge.pendingSyncLink = url
    }
  }

  override fun onStart() {
    super.onStart()
    // Binding starts the playback service; it turns itself into a foreground service while
    // music plays, so playback outlives this screen.
    val token = SessionToken(this, ComponentName(this, PlaybackService::class.java))
    controller = MediaController.Builder(this, token).buildAsync()
    contentResolver.registerContentObserver(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, true, mediaChanged)
    NativeBridge.setAppVisible(true)
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) LegacyTransferService.update(this)
  }

  override fun onResume() {
    super.onResume()
    NativeBridge.libraryChanged()
  }

  override fun onStop() {
    NativeBridge.setAppVisible(false)
    contentResolver.unregisterContentObserver(mediaChanged)
    controller?.let { MediaController.releaseFuture(it) }
    controller = null
    super.onStop()
  }

  fun pickMusicFolder() {
    val permission = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      Manifest.permission.READ_MEDIA_AUDIO
    } else {
      Manifest.permission.READ_EXTERNAL_STORAGE
    }
    if (ContextCompat.checkSelfPermission(this, permission) == PackageManager.PERMISSION_GRANTED) {
      openPicker()
    } else {
      askAudio.launch(permission)
    }
  }

  /** Android 10 requires storage access to play transferred songs by path. */
  fun requestTransferAudioAccess() {
    if (Build.VERSION.SDK_INT != Build.VERSION_CODES.Q || askedForTransferAudio ||
      !lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) return
    val permission = Manifest.permission.READ_EXTERNAL_STORAGE
    if (ContextCompat.checkSelfPermission(this, permission) == PackageManager.PERMISSION_GRANTED) return
    askedForTransferAudio = true
    askTransferAudio.launch(permission)
  }

  private fun openPicker() {
    // Start in Music, where most phones keep songs.
    val music = DocumentsContract.buildDocumentUri("com.android.externalstorage.documents", "primary:Music")
    pickTree.launch(music)
  }

  fun pickFiles(multiple: Boolean) {
    pickMultiple = multiple
    pickDocs.launch(arrayOf("*/*"))
  }

  fun exportFile(src: String, name: String) {
    pendingExportSrc = src
    val ext = name.substringAfterLast('.', "").lowercase()
    val mime = when (ext) {
      "m3u", "m3u8" -> "audio/x-mpegurl"
      "xspf" -> "application/xspf+xml"
      "csv" -> "text/csv"
      "json", "resonance-backup" -> "application/json"
      "txt" -> "text/plain"
      else -> "application/octet-stream"
    }
    val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
      addCategory(Intent.CATEGORY_OPENABLE)
      type = mime
      putExtra(Intent.EXTRA_TITLE, name)
    }
    createDoc.launch(intent)
  }

  /** Moves the given audio files to Android's system Trash via MediaStore (recoverable for 30 days). */
  fun trashAudioFiles(paths: Array<String>) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
      NativeBridge.answer(null, "Moving songs to Trash requires Android 11 or newer.")
      return
    }
    Thread {
      runCatching {
        val uris = ArrayList<Uri>()
        for (p in paths) {
          contentResolver.query(
            MediaStore.Audio.Media.EXTERNAL_CONTENT_URI,
            arrayOf(MediaStore.Audio.Media._ID),
            "${MediaStore.Audio.Media.DATA} = ?",
            arrayOf(p),
            null,
          )?.use { c ->
            if (c.moveToFirst()) {
              uris.add(ContentUris.withAppendedId(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, c.getLong(0)))
            }
          }
        }
        if (uris.isEmpty()) error("Couldn't find those songs in Android's media library.")
        val pi = MediaStore.createTrashRequest(contentResolver, uris, true)
        handler.post {
          trashMedia.launch(IntentSenderRequest.Builder(pi.intentSender).build())
        }
      }.onFailure { e ->
        NativeBridge.answer(null, e.message ?: "Couldn't move songs to Trash.")
      }
    }.start()
  }

  private fun displayName(uri: android.net.Uri): String? {
    contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
      if (c.moveToFirst()) {
        val i = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
        if (i >= 0 && !c.isNull(i)) return c.getString(i)
      }
    }
    return uri.lastPathSegment?.substringAfterLast('/')
  }
}
