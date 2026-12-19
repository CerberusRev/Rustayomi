package com.tetsuyomi.extensions

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.app.Application
import android.app.Dialog
import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.graphics.Color
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.text.TextUtils
import android.util.Log
import android.util.LruCache
import android.util.TypedValue
import android.view.Gravity
import android.view.KeyEvent
import android.view.ViewGroup
import android.view.WindowManager
import android.webkit.CookieManager
import android.webkit.WebResourceRequest
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.LinearLayout
import android.widget.TextView
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import eu.kanade.tachiyomi.network.NetworkHelper
import eu.kanade.tachiyomi.network.awaitSuccess
import eu.kanade.tachiyomi.source.CatalogueSource
import eu.kanade.tachiyomi.source.model.Filter
import eu.kanade.tachiyomi.source.model.Page
import eu.kanade.tachiyomi.source.model.SChapter
import eu.kanade.tachiyomi.source.model.SManga
import eu.kanade.tachiyomi.source.online.HttpSource
import java.io.File
import java.nio.charset.StandardCharsets.UTF_8
import java.util.UUID
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineExceptionHandler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.json.Json
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.Request
import okhttp3.Response
import org.json.JSONArray
import org.json.JSONObject
import uy.kohesive.injekt.Injekt
import uy.kohesive.injekt.api.InjektModule
import uy.kohesive.injekt.api.InjektRegistrar
import uy.kohesive.injekt.api.addSingletonFactory

@OptIn(ExperimentalSerializationApi::class)
@TauriPlugin
class ExtensionPlugin(private val hostActivity: Activity) : Plugin(hostActivity) {
    private val app: Application = hostActivity.application
    private val network = NetworkHelper(app)
    private val extensions = InstalledExtensions(app)
    private val worker = CoroutineScope(
        SupervisorJob() + Dispatchers.IO + CoroutineExceptionHandler { _, error ->
            Log.e("ExtensionPlugin", "Uncaught extension coroutine error", error)
        },
    )
    private val pageCache = LruCache<String, List<Page>>(24)
    private val imageCounter = AtomicLong(System.currentTimeMillis())
    @Volatile
    private var askedNotificationPermission = false
    private val images = File(app.cacheDir, "extension-images").apply {
        deleteRecursively()
        mkdirs()
    }

    init {
        Injekt.importModule(object : InjektModule {
            override fun InjektRegistrar.registerInjectables() {
                addSingletonFactory<Application> { app }
                addSingletonFactory<Context> { app }
                addSingletonFactory { network }
                addSingletonFactory {
                    Json {
                        ignoreUnknownKeys = true
                        explicitNulls = false
                        isLenient = true
                        coerceInputValues = true
                    }
                }
            }
        })
    }

    @Command
    fun dispatch(invoke: Invoke) {
        worker.launch {
            try {
                invoke.resolveObject(dispatchCommand(JSONObject(invoke.getRawArgs())))
            } catch (error: CancellationException) {
                throw error
            } catch (error: LinkageError) {
                Log.e("ExtensionPlugin", "Extension linkage error", error)
                invoke.reject("This extension needs an unsupported host API: ${error.message.orEmpty()}")
            } catch (error: Throwable) {
                Log.e("ExtensionPlugin", "Extension command failed", error)
                invoke.reject(error.cause?.message ?: error.message ?: "${error.javaClass.simpleName}: Extension command failed.")
            }
        }
    }

    private suspend fun dispatchCommand(args: JSONObject): Any {
        val command = args.getString("operation")
        if (command == "list") return extensions.list()
        if (command == "revoke_all_trust") return extensions.revokeAllTrust()
        if (command == "download_service") {
            val state = args.optString("state", "update")
            if (state == "stop") {
                DownloadForegroundService.stop(app)
            } else {
                maybeRequestNotificationPermission()
                DownloadForegroundService.update(
                    app,
                    args.optString("title", "Downloading chapters"),
                    args.optString("detail", ""),
                    args.optInt("progress", 0),
                    args.optInt("max", 0),
                )
            }
            return mapOf("ok" to true)
        }
        if (command == "clear_cookies") {
            network.cookieJar.removeAll()
            CookieManager.getInstance().flush()
            return mapOf("ok" to true)
        }
        if (command == "clear_webview_data") {
            network.cookieJar.removeAll()
            CookieManager.getInstance().flush()
            hostActivity.runOnUiThread {
                runCatching {
                    WebStorage.getInstance().deleteAllData()
                    WebView(hostActivity).apply {
                        clearCache(true)
                        clearFormData()
                        clearHistory()
                        destroy()
                    }
                }
            }
            return mapOf("ok" to true)
        }
        if (command == "clear_cache") {
            val httpCache = File(app.cacheDir, "network_cache")
            val freed = dirSize(httpCache) + dirSize(images)
            runCatching { network.client.cache?.evictAll() }
            httpCache.deleteRecursively()
            images.deleteRecursively()
            images.mkdirs()
            pageCache.evictAll()
            return mapOf("freedBytes" to freed)
        }
        if (command == "set_window_flags") {
            val keepScreenOn = if (args.has("keepScreenOn")) args.optBoolean("keepScreenOn", false) else null
            val secureScreen = if (args.has("secureScreen")) args.optBoolean("secureScreen", false) else null
            hostActivity.runOnUiThread {
                runCatching {
                    if (keepScreenOn != null) {
                        if (keepScreenOn) hostActivity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                        else hostActivity.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                    }
                    if (secureScreen != null) {
                        if (secureScreen) hostActivity.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
                        else hostActivity.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
                    }
                }
            }
            return mapOf("ok" to true)
        }
        if (command == "set_orientation") {
            val mode = args.optString("mode", "free")
            val orientation = when (mode) {
                "portrait" -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT
                "landscape" -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
                else -> ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
            }
            hostActivity.runOnUiThread {
                runCatching { hostActivity.requestedOrientation = orientation }
            }
            return mapOf("ok" to true)
        }
        if (command == "set_user_agent") {
            val ua = args.optString("userAgent", "").trim()
            network.setCustomUserAgent(ua.ifBlank { null })
            return mapOf("userAgent" to network.defaultUserAgent)
        }
        if (command == "set_notification_privacy") {
            val hide = args.optBoolean("hideContent", false)
            app.getSharedPreferences("tetsuyomi_prefs", Context.MODE_PRIVATE)
                .edit()
                .putBoolean("hide_notification_content", hide)
                .apply()
            return mapOf("ok" to true)
        }
        if (command == "open_notification_settings") {
            hostActivity.runOnUiThread {
                runCatching {
                    val intent = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                        Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).apply {
                            putExtra(Settings.EXTRA_APP_PACKAGE, app.packageName)
                        }
                    } else {
                        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
                            data = Uri.fromParts("package", app.packageName, null)
                        }
                    }
                    hostActivity.startActivity(intent)
                }
            }
            return mapOf("ok" to true)
        }
        if (command == "open_battery_settings") {
            hostActivity.runOnUiThread {
                runCatching {
                    val intent = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
                        Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)
                    } else {
                        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
                            data = Uri.fromParts("package", app.packageName, null)
                        }
                    }
                    hostActivity.startActivity(intent)
                }.onFailure {
                    runCatching {
                        hostActivity.startActivity(
                            Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
                                data = Uri.fromParts("package", app.packageName, null)
                            },
                        )
                    }
                }
            }
            return mapOf("ok" to true)
        }
        if (command == "check_network") {
            val cm = app.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
            val active = cm?.activeNetwork
            val caps = active?.let { cm.getNetworkCapabilities(it) }
            val wifi = caps?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true ||
                caps?.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) == true
            val metered = cm?.isActiveNetworkMetered ?: false
            return mapOf("wifi" to wifi, "metered" to metered)
        }
        if (command == "device_info") {
            val cacheBytes = dirSize(File(app.cacheDir, "network_cache")) + dirSize(images)
            val downloadBytes = dirSize(File(app.filesDir, "downloads"))
            val backupFile = File(File(app.filesDir, "backups"), "tetsuyomi-backup-latest.json")
            return mapOf(
                "userAgent" to network.defaultUserAgent,
                "defaultUserAgent" to network.systemDefaultUserAgent,
                "cacheBytes" to cacheBytes,
                "downloadBytes" to downloadBytes,
                "backupExists" to backupFile.exists(),
                "backupUpdatedAt" to if (backupFile.exists()) backupFile.lastModified() else 0L,
                "androidSdk" to Build.VERSION.SDK_INT,
                "androidRelease" to Build.VERSION.RELEASE,
                "deviceModel" to "${Build.MANUFACTURER} ${Build.MODEL}".trim(),
            )
        }
        val pkg = args.getString("packageName")
        when (command) {
            "install" -> {
                val installed = extensions.install(pkg, args.getString("address"), args.getString("signer"))
                pageCache.evictAll()
                return installed
            }
            "state" -> return extensions.state(pkg)
            "trust" -> return extensions.trust(pkg, args.getString("signer"), args.optBoolean("trustAllBySigner", false))
            "enable" -> return extensions.setEnabled(pkg, args.getString("sourceId"), args.getBoolean("enabled"))
            "remove" -> {
                extensions.forget(pkg)
                pageCache.evictAll()
                return mapOf("installed" to false)
            }
        }

        val sourceId = args.getString("sourceId")
        val source = extensions.source(pkg, sourceId)
        return when (command) {
            "webview" -> {
                val online = source as? HttpSource ?: error("This source does not have a website to open.")
                val requested = args.optString("url").takeIf { it.isNotBlank() }
                val rawUrl = when {
                    requested == null -> online.getHomeUrl()
                    requested.startsWith("http://") || requested.startsWith("https://") -> requested
                    else -> online.baseUrl.trimEnd('/') + "/" + requested.trimStart('/')
                }
                val valid = rawUrl.toHttpUrlOrNull() ?: error("Invalid source URL.")
                require(valid.scheme == "http" || valid.scheme == "https") { "Unsupported website URL." }
                openWebView(online.name, valid.toString(), online.headers.toMap())
            }
            "filters" -> {
                val filterList = source.getFilterList()
                mapOf(
                    "filters" to filterList.map(::serializeFilter),
                    "supportsLatest" to source.supportsLatest,
                )
            }
            "browse" -> {
                val page = args.getInt("page")
                val query = args.getString("query")
                val mode = args.optString("mode", "popular")
                val filterArray = args.optJSONArray("filters")
                val list = when {
                    filterArray != null && filterArray.length() > 0 -> {
                        val filterList = source.getFilterList()
                        applyFilterStates(filterList, filterArray)
                        source.getSearchManga(page, query, filterList)
                    }
                    query.isNotBlank() -> source.getSearchManga(page, query, source.getFilterList())
                    mode == "latest" && source.supportsLatest -> source.getLatestUpdates(page)
                    else -> source.getPopularManga(page)
                }
                mapOf(
                    "entries" to list.mangas.map { manga(pkg, source, it) },
                    "next" to if (list.hasNextPage) page + 1 else null,
                    "supportsLatest" to source.supportsLatest,
                )
            }
            "chapters" -> {
                val entry = SManga.create().apply {
                    url = args.getString("url")
                    title = args.getString("title")
                }
                val result = source.getMangaUpdate(entry, emptyList(), true, true)
                mapOf("manga" to manga(pkg, source, result.manga, entry.url),
                    "entries" to result.chapters.map { chapter ->
                        mapOf(
                            "id" to itemId(pkg, sourceId, chapter.url),
                            "url" to chapter.url,
                            "label" to chapter.name,
                            "title" to "",
                            "scanlator" to chapter.scanlator?.takeIf { it.isNotBlank() },
                            "dateUpload" to chapter.date_upload.takeIf { it > 0L },
                            "chapterNumber" to chapter.chapter_number.takeIf { it.isFinite() && it >= 0f },
                            "source" to mapOf("packageName" to pkg, "sourceId" to sourceId),
                        )
                    })
            }
            "open", "page" -> {
                val chapterUrl = args.getString("url")
                val key = itemId(pkg, sourceId, chapterUrl)
                if (args.optBoolean("refresh", false)) {
                    pageCache.remove(key)
                }
                val pages = pageCache.get(key) ?: source.getPageList(SChapter.create().apply {
                    url = chapterUrl
                    name = args.getString("label")
                }).also {
                    check(it.isNotEmpty()) { "This chapter has no readable pages." }
                    pageCache.put(key, it)
                }
                if (command == "open") mapOf("pages" to pages.size)
                else {
                    val page = pages.getOrNull(args.getInt("page")) ?: error("Invalid chapter page.")
                    val online = source as? HttpSource ?: error("This source does not provide HTTP page images.")
                    if (page.imageUrl.isNullOrBlank()) page.imageUrl = online.getImageUrl(page)
                    imageFile(online.getImage(page), 32L * 1024 * 1024)
                }
            }
            "cover" -> {
                val online = source as? HttpSource ?: error("This source does not provide HTTP covers.")
                val rawUrl = args.getString("url").trim().replace(" ", "%20")
                val resolved = if (rawUrl.startsWith("http://") || rawUrl.startsWith("https://")) rawUrl
                    else online.baseUrl.trimEnd('/') + "/" + rawUrl.trimStart('/')
                val address = resolved.toHttpUrlOrNull() ?: error("Invalid cover URL.")
                val request = Request.Builder()
                    .url(address)
                    .headers(online.headers)
                    .header("Cache-Control", "no-store")
                    .build()
                imageFile(online.client.newCall(request).awaitSuccess(), 15L * 1024 * 1024)
            }
            else -> error("Unknown extension operation.")
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    private suspend fun openWebView(title: String, targetUrl: String, headers: Map<String, String>): Map<String, Any> {
        val result = CompletableDeferred<Map<String, Any>>()
        hostActivity.runOnUiThread {
            try {
                if (hostActivity.isFinishing || hostActivity.isDestroyed) {
                    result.completeExceptionally(IllegalStateException("Activity is no longer available."))
                    return@runOnUiThread
                }
                val density = hostActivity.resources.displayMetrics.density
                fun dp(value: Int) = (value * density).toInt()

                val dialog = Dialog(hostActivity, android.R.style.Theme_DeviceDefault_NoActionBar_Fullscreen)
                val root = LinearLayout(hostActivity).apply {
                    orientation = LinearLayout.VERTICAL
                    setBackgroundColor(Color.parseColor("#141122"))
                    fitsSystemWindows = true
                }

                val urlView = TextView(hostActivity).apply {
                    text = targetUrl
                    setTextColor(Color.parseColor("#ABA2C4"))
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
                    isSingleLine = true
                    ellipsize = TextUtils.TruncateAt.END
                }

                val titleView = TextView(hostActivity).apply {
                    text = title
                    setTextColor(Color.parseColor("#F0ECF9"))
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
                    isSingleLine = true
                    ellipsize = TextUtils.TruncateAt.END
                }

                val titleStack = LinearLayout(hostActivity).apply {
                    orientation = LinearLayout.VERTICAL
                    layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
                    addView(titleView)
                    addView(urlView)
                }

                val webView = WebView(hostActivity).apply {
                    layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f)
                    setBackgroundColor(Color.parseColor("#141122"))
                }

                fun actionLabel(label: String, onClick: () -> Unit) = TextView(hostActivity).apply {
                    text = label
                    setTextColor(Color.parseColor("#C0A3FF"))
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
                    setPadding(dp(12), dp(8), dp(12), dp(8))
                    gravity = Gravity.CENTER
                    setOnClickListener { onClick() }
                }

                val reloadBtn = actionLabel("Reload") { webView.reload() }
                val doneBtn = actionLabel("Done") { dialog.dismiss() }

                val topBar = LinearLayout(hostActivity).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                    setBackgroundColor(Color.parseColor("#1D182F"))
                    setPadding(dp(16), dp(10), dp(8), dp(10))
                    addView(titleStack)
                    addView(reloadBtn)
                    addView(doneBtn)
                }

                val cookieManager = CookieManager.getInstance()
                cookieManager.setAcceptCookie(true)
                cookieManager.setAcceptThirdPartyCookies(webView, true)

                val ua = headers.entries.firstOrNull { it.key.equals("User-Agent", ignoreCase = true) }?.value
                    ?: network.defaultUserAgent
                webView.settings.apply {
                    javaScriptEnabled = true
                    domStorageEnabled = true
                    useWideViewPort = true
                    loadWithOverviewMode = true
                    userAgentString = ua
                }

                var currentUrl = targetUrl
                webView.webViewClient = object : WebViewClient() {
                    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                        val scheme = request.url?.scheme?.lowercase()
                        return scheme != "http" && scheme != "https"
                    }

                    override fun onPageFinished(view: WebView, url: String?) {
                        if (!url.isNullOrBlank()) {
                            currentUrl = url
                            urlView.text = url
                        }
                        cookieManager.flush()
                    }
                }

                root.addView(topBar)
                root.addView(webView)
                dialog.setContentView(root)

                dialog.setOnKeyListener { _, keyCode, event ->
                    if (keyCode == KeyEvent.KEYCODE_BACK && event.action == KeyEvent.ACTION_UP) {
                        if (webView.canGoBack()) {
                            webView.goBack()
                            true
                        } else {
                            dialog.dismiss()
                            true
                        }
                    } else false
                }

                dialog.setOnDismissListener {
                    cookieManager.flush()
                    runCatching {
                        root.removeView(webView)
                        webView.stopLoading()
                        webView.destroy()
                    }
                    result.complete(mapOf("closed" to true, "url" to currentUrl))
                }

                dialog.show()
                webView.loadUrl(targetUrl, headers)
            } catch (error: Exception) {
                result.completeExceptionally(error)
            }
        }
        return result.await()
    }

    private fun maybeRequestNotificationPermission() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU || askedNotificationPermission) return
        if (app.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) return
        askedNotificationPermission = true
        hostActivity.runOnUiThread {
            runCatching {
                if (!hostActivity.isFinishing && !hostActivity.isDestroyed) {
                    hostActivity.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 4108)
                }
            }
        }
    }

    private fun serializeFilter(filter: Filter<*>): Map<String, Any?> = when (filter) {
        is Filter.Header -> mapOf("type" to "header", "name" to filter.name)
        is Filter.Separator -> mapOf("type" to "separator", "name" to filter.name)
        is Filter.Select<*> -> mapOf(
            "type" to "select",
            "name" to filter.name,
            "values" to filter.values.map { it?.toString().orEmpty() },
            "state" to filter.state,
        )
        is Filter.Text -> mapOf(
            "type" to "text",
            "name" to filter.name,
            "state" to filter.state,
        )
        is Filter.CheckBox -> mapOf(
            "type" to "checkbox",
            "name" to filter.name,
            "state" to filter.state,
        )
        is Filter.TriState -> mapOf(
            "type" to "tristate",
            "name" to filter.name,
            "state" to filter.state,
        )
        is Filter.Sort -> mapOf(
            "type" to "sort",
            "name" to filter.name,
            "values" to filter.values.toList(),
            "state" to filter.state?.let { mapOf("index" to it.index, "ascending" to it.ascending) },
        )
        is Filter.Group<*> -> mapOf(
            "type" to "group",
            "name" to filter.name,
            "children" to filter.state.mapNotNull { (it as? Filter<*>)?.let(::serializeFilter) },
        )
    }

    private fun applyFilterStates(filters: List<*>, arr: JSONArray) {
        val count = minOf(filters.size, arr.length())
        for (i in 0 until count) {
            val item = arr.optJSONObject(i) ?: continue
            when (val f = filters[i]) {
                is Filter.Select<*> -> {
                    if (item.has("state") && f.values.isNotEmpty()) {
                        f.state = item.optInt("state", f.state).coerceIn(0, f.values.size - 1)
                    }
                }
                is Filter.Text -> {
                    if (item.has("state")) f.state = item.optString("state", f.state)
                }
                is Filter.CheckBox -> {
                    if (item.has("state")) f.state = item.optBoolean("state", f.state)
                }
                is Filter.TriState -> {
                    if (item.has("state")) f.state = item.optInt("state", f.state).coerceIn(0, 2)
                }
                is Filter.Sort -> {
                    val st = item.optJSONObject("state")
                    if (st != null && f.values.isNotEmpty()) {
                        f.state = Filter.Sort.Selection(
                            st.optInt("index", 0).coerceIn(0, f.values.size - 1),
                            st.optBoolean("ascending", false),
                        )
                    }
                }
                is Filter.Group<*> -> {
                    val kids = item.optJSONArray("children")
                    if (kids != null) applyFilterStates(f.state, kids)
                }
            }
        }
    }

    private fun manga(pkg: String, source: CatalogueSource, manga: SManga, url: String = manga.url) = mapOf(
        "id" to itemId(pkg, source.id.toString(), url),
        "url" to url,
        "title" to manga.title,
        "author" to manga.author?.takeIf { it.isNotBlank() },
        "artist" to manga.artist?.takeIf { it.isNotBlank() },
        "genre" to manga.genre?.takeIf { it.isNotBlank() },
        "status" to manga.status.takeIf { it > 0 },
        "description" to manga.description,
        "cover" to manga.thumbnail_url,
        "sourceName" to source.name,
        "source" to mapOf("packageName" to pkg, "sourceId" to source.id.toString()),
    )

    private fun itemId(pkg: String, source: String, url: String): String =
        UUID.nameUUIDFromBytes(listOf(pkg, source, url).joinToString("\u0000").toByteArray(UTF_8)).toString()

    private fun dirSize(dir: File): Long {
        if (!dir.exists()) return 0L
        if (dir.isFile) return dir.length()
        return dir.listFiles().orEmpty().sumOf { dirSize(it) }
    }

    private fun imageFile(response: Response, limit: Long): Map<String, String> = response.use {
        val body = it.body
        images.mkdirs()
        val file = File(images, "image-${imageCounter.incrementAndGet()}.bin")
        try {
            file.outputStream().use { output -> body.byteStream().copyBounded(output, limit) }
            require(file.length() > 0) { "The extension returned an empty image." }
            mapOf("file" to file.name)
        } catch (error: Exception) {
            file.delete()
            throw error
        }
    }
}
