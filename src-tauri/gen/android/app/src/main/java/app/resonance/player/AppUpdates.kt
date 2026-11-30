package app.resonance.player

import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.Settings
import androidx.core.content.FileProvider
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.net.URL
import java.security.MessageDigest
import java.util.concurrent.FutureTask
import java.util.concurrent.TimeUnit
import javax.net.ssl.HttpsURLConnection

/** Checks the GitHub Android releases and hands a verified APK to the system installer. */
internal object AppUpdates {
  private const val REPO = "giorgigorokhovi17/resonance"
  private const val PAGE_SIZE = 100
  private const val MAX_APK_SIZE = 128L * 1024 * 1024
  private val tagPattern = Regex("""v(\d+\.\d+\.\d+)-android""")
  private val shaPattern = Regex("sha256:[a-fA-F0-9]{64}")
  private var offer: Offer? = null

  private data class Version(val major: Int, val minor: Int, val patch: Int) : Comparable<Version> {
    override fun compareTo(other: Version) = compareValuesBy(this, other, Version::major, Version::minor, Version::patch)

    companion object {
      fun parse(text: String): Version? {
        val parts = text.split('.').map { it.toIntOrNull() }
        if (parts.size != 3 || parts.any { it == null || it < 0 }) return null
        return Version(parts[0]!!, parts[1]!!, parts[2]!!)
      }
    }
  }

  private data class Offer(val version: String, val url: String, val size: Long, val sha256: String)

  private fun connection(url: String) = (URL(url).openConnection() as HttpsURLConnection).apply {
    connectTimeout = 15_000
    readTimeout = 30_000
    setRequestProperty("User-Agent", "Undertone Android")
  }

  private fun releases(page: Int): JSONArray {
    val request = connection("https://api.github.com/repos/$REPO/releases?per_page=$PAGE_SIZE&page=$page")
    request.setRequestProperty("Accept", "application/vnd.github+json")
    return try {
      when (request.responseCode) {
        200 -> request.inputStream.bufferedReader().use { JSONArray(it.readText()) }
        403, 429 -> throw IOException("GitHub is limiting update checks. Try again later.")
        else -> throw IOException("Couldn't read the Android releases from GitHub.")
      }
    } finally {
      request.disconnect()
    }
  }

  private fun binary(release: JSONObject, tag: String, version: String): Offer? {
    val assets = release.optJSONArray("assets") ?: return null
    val name = "Undertone_${version}_arm64.apk"
    val url = "https://github.com/$REPO/releases/download/$tag/$name"
    for (i in 0 until assets.length()) {
      val asset = assets.optJSONObject(i) ?: continue
      if (asset.optString("name") != name || asset.optString("state") != "uploaded" || asset.optString("browser_download_url") != url) continue
      val size = asset.optLong("size")
      val digest = asset.optString("digest")
      if (size in 1L..MAX_APK_SIZE && shaPattern.matches(digest)) return Offer(version, url, size, digest.substringAfter(':').lowercase())
    }
    return null
  }

  @Synchronized
  fun check(context: Context): JSONObject? {
    val installed = installed(context)
    val current = Version.parse(installed.versionName.orEmpty()) ?: error("Couldn't read the installed version.")
    var bestVersion = current
    var bestOffer: Offer? = null
    var page = 1
    while (true) {
      val list = releases(page++)
      for (i in 0 until list.length()) {
        val release = list.optJSONObject(i) ?: continue
        if (release.optBoolean("draft") || release.optBoolean("prerelease")) continue
        val tag = release.optString("tag_name")
        val version = tagPattern.matchEntire(tag)?.groupValues?.get(1) ?: continue
        val parsed = Version.parse(version) ?: continue
        if (parsed <= bestVersion) continue
        val apk = binary(release, tag, version) ?: continue
        bestVersion = parsed
        bestOffer = apk
      }
      if (list.length() < PAGE_SIZE) break
    }
    offer = bestOffer
    return bestOffer?.let { JSONObject().put("version", it.version).put("size", it.size) }
  }

  @Synchronized
  @Suppress("DEPRECATION") // The int flags overload also works before Android 13.
  fun install(screen: MainActivity, version: String): String {
    val apk = offer?.takeIf { it.version == version } ?: error("Check for updates again first.")
    if (!screen.packageManager.canRequestPackageInstalls()) {
      return onScreen(screen, "permission") {
        Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${screen.packageName}"))
      }
    }
    val file = download(screen, apk)
    val pm = screen.packageManager
    val current = installed(screen)
    val archive = pm.getPackageArchiveInfo(file.absolutePath, PackageManager.GET_SIGNING_CERTIFICATES)
      ?: error("Couldn't read the downloaded APK.")
    check(archive.packageName == current.packageName && archive.versionName == apk.version && archive.longVersionCode > current.longVersionCode) {
      "The APK doesn't match this Undertone update."
    }
    val signers = current.signingInfo?.apkContentsSigners?.toSet()
    check(!signers.isNullOrEmpty() && signers == archive.signingInfo?.apkContentsSigners?.toSet()) {
      "The APK is signed with a different key from this installation."
    }
    return onScreen(screen, "installer") {
      val uri = FileProvider.getUriForFile(screen, "${screen.packageName}.fileprovider", file)
      Intent(Intent.ACTION_VIEW)
        .setDataAndType(uri, "application/vnd.android.package-archive")
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }
  }

  @Suppress("DEPRECATION")
  private fun installed(context: Context): PackageInfo =
    context.packageManager.getPackageInfo(context.packageName, PackageManager.GET_SIGNING_CERTIFICATES)

  private fun onScreen(screen: MainActivity, result: String, intent: () -> Intent): String {
    val task = FutureTask {
      check(!screen.isFinishing && !screen.isDestroyed) { "Open Undertone and try again." }
      screen.startActivity(intent())
      result
    }
    screen.runOnUiThread(task)
    return task.get(10, TimeUnit.SECONDS)
  }

  private fun download(context: Context, apk: Offer): File {
    val directory = File(context.cacheDir, "app-updates").apply { mkdirs() }
    val ready = File(directory, "Undertone.apk")
    if (ready.isFile && ready.length() == apk.size && hash(ready) == apk.sha256) return ready
    val temporary = File.createTempFile("undertone-", ".part", directory)
    val request = connection(apk.url)
    try {
      if (request.responseCode != 200) throw IOException("Couldn't download the Android update from GitHub.")
      var size = 0L
      val digest = MessageDigest.getInstance("SHA-256")
      request.inputStream.use { input ->
        temporary.outputStream().buffered().use { output ->
          val buffer = ByteArray(64 * 1024)
          while (true) {
            val count = input.read(buffer)
            if (count < 0) break
            size += count
            if (size > apk.size) throw IOException("The update file is larger than expected.")
            output.write(buffer, 0, count)
            digest.update(buffer, 0, count)
          }
        }
      }
      if (size != apk.size || digest.digest().hex() != apk.sha256) throw IOException("The update file failed its checksum.")
      if (!temporary.renameTo(ready)) throw IOException("Couldn't save the Android update.")
      return ready
    } finally {
      request.disconnect()
      temporary.delete()
    }
  }

  private fun hash(file: File): String {
    val digest = MessageDigest.getInstance("SHA-256")
    file.inputStream().use { input ->
      val buffer = ByteArray(64 * 1024)
      while (true) {
        val count = input.read(buffer)
        if (count < 0) break
        digest.update(buffer, 0, count)
      }
    }
    return digest.digest().hex()
  }

  private fun ByteArray.hex() = joinToString("") { "%02x".format(it) }
}
