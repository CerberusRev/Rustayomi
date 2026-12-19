package com.tetsuyomi.extensions

import android.content.Context
import android.content.pm.PackageManager
import android.util.LruCache
import com.android.apksig.ApkVerifier
import dalvik.system.PathClassLoader
import eu.kanade.tachiyomi.source.CatalogueSource
import eu.kanade.tachiyomi.source.Source
import eu.kanade.tachiyomi.source.SourceFactory
import java.io.File
import java.io.IOException
import java.security.MessageDigest
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

internal class InstalledExtensions(private val context: Context) {
    private val root = File(context.noBackupFilesDir, "extensions").apply { mkdirs() }
    private val settings = context.getSharedPreferences("extension-trust", Context.MODE_PRIVATE)
    private val http = OkHttpClient.Builder()
        .followSslRedirects(false)
        .callTimeout(60, java.util.concurrent.TimeUnit.SECONDS)
        .build()
    private val loaded = LruCache<String, List<CatalogueSource>>(12)
    private val verified = LruCache<String, InstalledApk>(32)

    @Synchronized
    fun install(packageName: String, url: String, expectedSigner: String): Map<String, Any> {
        val destination = packageFile(packageName)
        val uri = url.toHttpUrlOrNull()
        require(uri?.isHttps == true && uri.encodedPath.endsWith(".apk") &&
            uri.username.isEmpty() && uri.password.isEmpty()) { "Enter an HTTPS APK URL." }
        require(expectedSigner.matches(Regex("[a-fA-F0-9]{64}"))) { "The repository did not provide a valid signer." }
        val staged = File.createTempFile("extension-", ".apk", root)
        try {
            http.newCall(Request.Builder().url(uri).build()).execute().use { response ->
                check(response.isSuccessful) { "Extension download failed (HTTP ${response.code})." }
                val body = response.body
                staged.outputStream().use { output ->
                    // Android requires dynamically loaded code to be read-only.
                    check(staged.setReadOnly()) { "Could not protect the extension APK." }
                    body.byteStream().copyBounded(output, 32L * 1024 * 1024)
                }
            }
            val apk = inspect(staged)
            require(apk.name == packageName) { "The downloaded APK has a different package name." }
            require(apk.signer.equals(expectedSigner, ignoreCase = true)) {
                "The APK signer differs from the repository signer."
            }
            if (destination.exists()) {
                val previous = installed(packageName)
                require(previous.signer == apk.signer) { "The update has a different signer." }
                require(previous.versionCode <= apk.versionCode) { "Extension downgrades are unsupported." }
            }
            check(staged.renameTo(destination)) { "Could not install the extension." }
            loaded.remove(packageName)
            verified.put(packageName, apk.copy(file = destination))
            return state(packageName)
        } finally {
            staged.delete()
        }
    }

    @Synchronized
    fun list(): Map<String, Any> {
        val trustedSigners = settings.all.entries
            .filter { it.key.startsWith("trusted_signer:") && it.value == true }
            .map { it.key.removePrefix("trusted_signer:") }
            .sorted()
        val extensions = root.listFiles().orEmpty()
            .filter { it.name.startsWith("eu.kanade.tachiyomi.extension.") && it.extension == "apk" }
            .map { file ->
                val pkg = file.nameWithoutExtension
                try {
                    state(pkg) + mapOf("packageName" to pkg)
                } catch (error: Exception) {
                    mapOf("packageName" to pkg, "name" to pkg.substringAfterLast('.'), "error" to (error.message ?: "Invalid extension."))
                }
            }.sortedBy { it["name"].toString() }
        return mapOf("extensions" to extensions, "trustedSigners" to trustedSigners)
    }

    @Synchronized
    fun state(packageName: String): Map<String, Any> {
        if (!packageFile(packageName).isFile) return mapOf("installed" to false)
        val apk = installed(packageName)
        val bySigner = settings.getBoolean("trusted_signer:${apk.signer}", false)
        val trusted = bySigner || settings.getString("trust:$packageName", null) == apk.signer
        val state = mutableMapOf<String, Any>(
            "installed" to true,
            "trusted" to trusted,
            "trustedBySigner" to bySigner,
            "signer" to apk.signer,
            "version" to apk.version,
            "name" to apk.label,
            "nsfw" to apk.nsfw,
            "contentWarning" to apk.contentWarning,
        )
        if (trusted) {
            state["sources"] = try {
                sources(apk).map { source ->
                    val id = source.id.toString()
                    mapOf(
                        "id" to id,
                        "name" to source.name,
                        "language" to source.lang,
                        "supportsLatest" to source.supportsLatest,
                        "nsfw" to apk.nsfw,
                        "enabled" to enabled(packageName, id),
                    )
                }
            } catch (error: LinkageError) {
                state["error"] = "This extension needs an unsupported host API: ${error.message.orEmpty()}"
                emptyList<Map<String, Any>>()
            } catch (error: Exception) {
                state["error"] = error.cause?.message ?: error.message ?: "Could not load extension."
                emptyList<Map<String, Any>>()
            }
        }
        return state
    }

    @Synchronized
    fun trust(packageName: String, signer: String, trustAllBySigner: Boolean = false): Map<String, Any> {
        val apk = installed(packageName)
        require(apk.signer == signer) { "The APK signer changed. Review the installed package again." }
        val edit = settings.edit().putString("trust:$packageName", signer)
        if (trustAllBySigner) {
            edit.putBoolean("trusted_signer:$signer", true)
        }
        check(edit.commit()) { "Could not save extension trust." }
        return state(packageName)
    }

    @Synchronized
    fun revokeAllTrust(): Map<String, Any> {
        val edit = settings.edit()
        var revoked = 0
        settings.all.keys
            .filter { it.startsWith("trust:") || it.startsWith("trusted_signer:") }
            .forEach {
                edit.remove(it)
                revoked++
            }
        check(edit.commit()) { "Could not revoke extension trust." }
        loaded.evictAll()
        return mapOf("revoked" to revoked)
    }

    @Synchronized
    fun setEnabled(packageName: String, id: String, enable: Boolean): Map<String, Any> {
        check(sources(trusted(packageName)).any { it.id.toString() == id }) { "The extension does not provide this source." }
        check(settings.edit().putBoolean("enabled:$packageName:$id", enable).commit()) { "Could not save the source selection." }
        return state(packageName)
    }

    @Synchronized
    fun forget(packageName: String) {
        val apk = packageFile(packageName)
        if (apk.exists()) check(apk.delete()) { "Could not remove the extension." }
        loaded.remove(packageName)
        verified.remove(packageName)
        val edit = settings.edit().remove("trust:$packageName")
        settings.all.keys.filter { it.startsWith("enabled:$packageName:") }.forEach { edit.remove(it) }
        check(edit.commit()) { "Could not clear extension settings." }
    }

    @Synchronized
    fun source(packageName: String, id: String): CatalogueSource {
        val apk = trusted(packageName)
        check(enabled(packageName, id)) { "Enable this source before using it." }
        return sources(apk).firstOrNull { it.id.toString() == id } ?: error("The source is unavailable.")
    }

    private fun enabled(name: String, id: String) = settings.getBoolean("enabled:$name:$id", false)

    private fun trusted(name: String): InstalledApk = installed(name).also {
        val ok = settings.getBoolean("trusted_signer:${it.signer}", false) ||
            settings.getString("trust:$name", null) == it.signer
        check(ok) { "Trust this extension before using it." }
    }

    private fun installed(name: String): InstalledApk = verified.get(name) ?: inspect(packageFile(name)).also {
        require(it.name == name) { "The installed APK has a different package name." }
        verified.put(name, it)
    }

    private fun packageFile(name: String): File {
        require(name.matches(Regex("eu\\.kanade\\.tachiyomi\\.extension\\.[A-Za-z0-9_.]+")) &&
            !name.contains("..")) { "Invalid extension package name." }
        return File(root, "$name.apk")
    }

    private fun sources(apk: InstalledApk): List<CatalogueSource> {
        val existing = loaded.get(apk.name)
        if (existing != null) return existing
        val loader = ExtensionClassLoader(apk.file.absolutePath, context.classLoader)
        val entries = apk.classes.split(';').filter { it.isNotBlank() }
        val result = entries.flatMap { entry ->
            val className = if (entry.startsWith('.')) apk.name + entry else entry
            val type = Class.forName(className, false, loader)
            require(type.classLoader === loader) { "The extension entry point is outside its APK." }
            when (val instance = type.getDeclaredConstructor().newInstance()) {
                is SourceFactory -> instance.createSources()
                is Source -> listOf(instance)
                else -> error("Invalid extension source entry point.")
            }
        }.filterIsInstance<CatalogueSource>().distinctBy { it.id }
        check(result.isNotEmpty()) { "The extension did not provide a supported browse source." }
        loaded.put(apk.name, result)
        return result
    }

    @Suppress("DEPRECATION")
    private fun inspect(file: File): InstalledApk {
        require(file.isFile && !file.canWrite()) { "The extension APK is missing or writable." }
        val verified = ApkVerifier.Builder(file).setMinCheckedPlatformVersion(24).build().verify()
        check(verified.isVerified && verified.signerCertificates.size == 1) { "The APK signature could not be verified." }
        val signer = MessageDigest.getInstance("SHA-256")
            .digest(verified.signerCertificates.single().encoded).joinToString("") { "%02x".format(it) }
        val info = context.packageManager.getPackageArchiveInfo(
            file.absolutePath, PackageManager.GET_CONFIGURATIONS or PackageManager.GET_META_DATA,
        ) ?: error("Could not read the extension APK manifest.")
        require(info.reqFeatures.orEmpty().any { it.name == "tachiyomi.extension" }) { "This APK is not a Tachiyomi extension." }
        val application = info.applicationInfo ?: error("The APK has no application manifest.")
        require(application.minSdkVersion <= android.os.Build.VERSION.SDK_INT) {
            "This extension requires Android API ${application.minSdkVersion} or newer."
        }
        val meta = application.metaData ?: error("The APK has no extension metadata.")
        val version = info.versionName ?: error("The extension has no version.")
        val abi = meta.get("tachiyomix.extensionLib")?.toString() ?: version.substringBeforeLast('.')
        require(abi in listOf("1.4", "1.6")) { "Unsupported extension API $abi." }
        val classes = meta.getString("tachiyomi.extension.class") ?: error("The extension has no source entry point.")
        val versionCode = if (android.os.Build.VERSION.SDK_INT >= 28) info.longVersionCode else info.versionCode.toLong()
        val label = meta.getString("tachiyomix.name") ?: info.packageName.substringAfterLast('.')
        val rawWarning = meta.get("tachiyomix.contentWarning")?.toString().orEmpty()
        val nsfwMeta = meta.getInt("tachiyomi.extension.nsfw", 0) == 1 ||
            meta.getBoolean("tachiyomi.extension.nsfw", false)
        val nsfw = nsfwMeta || rawWarning.equals("CONTENT_WARNING_NSFW", ignoreCase = true) ||
            rawWarning.equals("nsfw", ignoreCase = true)
        val contentWarning = when {
            nsfw -> "nsfw"
            rawWarning.contains("MIXED", ignoreCase = true) -> "mixed"
            else -> "safe"
        }
        return InstalledApk(file, info.packageName, label, version, versionCode, signer, classes, nsfw, contentWarning)
    }
}

/**
 * Extension class loader that loads `org.chromium.support_lib_boundary.*` child-first so
 * extensions bundling newer WebView support-library boundary interfaces (e.g. Keiyoushi's
 * `WebViewGlueBridge` using `getJavaScriptWorld` / `addJavaScriptOnEvent`) are not shadowed
 * by Tauri's older `androidx.webkit` dependency in the host class loader.
 */
private class ExtensionClassLoader(
    dexPath: String,
    parent: ClassLoader?,
) : PathClassLoader(dexPath, parent) {
    override fun loadClass(name: String, resolve: Boolean): Class<*> {
        if (name.startsWith("org.chromium.support_lib_boundary.")) {
            findLoadedClass(name)?.let { return it }
            try {
                return findClass(name)
            } catch (_: ClassNotFoundException) {
                // Fall back to host class loader if the extension doesn't bundle it.
            }
        }
        return super.loadClass(name, resolve)
    }
}

private data class InstalledApk(
    val file: File,
    val name: String,
    val label: String,
    val version: String,
    val versionCode: Long,
    val signer: String,
    val classes: String,
    val nsfw: Boolean,
    val contentWarning: String,
)

internal fun java.io.InputStream.copyBounded(output: java.io.OutputStream, limit: Long) {
    val buffer = ByteArray(16 * 1024)
    var total = 0L
    while (true) {
        val count = read(buffer)
        if (count < 0) return
        total += count
        if (total > limit) throw IOException("The downloaded file exceeds the size limit.")
        output.write(buffer, 0, count)
    }
}
