package com.rustayomi.extensions

import android.app.Activity
import android.util.LruCache
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import eu.kanade.tachiyomi.network.NetworkHelper
import eu.kanade.tachiyomi.network.awaitSuccess
import eu.kanade.tachiyomi.source.CatalogueSource
import eu.kanade.tachiyomi.source.model.Page
import eu.kanade.tachiyomi.source.model.SChapter
import eu.kanade.tachiyomi.source.model.SManga
import eu.kanade.tachiyomi.source.online.HttpSource
import java.io.File
import java.nio.charset.StandardCharsets.UTF_8
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.serialization.json.Json
import okhttp3.Request
import okhttp3.Response
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import org.json.JSONObject
import uy.kohesive.injekt.Injekt
import uy.kohesive.injekt.api.InjektModule
import uy.kohesive.injekt.api.InjektRegistrar
import uy.kohesive.injekt.api.addSingletonFactory

@TauriPlugin
class ExtensionPlugin(activity: Activity) : Plugin(activity) {
    private val app = activity.application
    private val extensions = InstalledExtensions(app)
    private val worker = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val pageCache = LruCache<String, List<Page>>(8)
    private val images = File(app.cacheDir, "extension-images").apply {
        deleteRecursively()
        mkdirs()
    }

    init {
        Injekt.importModule(object : InjektModule {
            override fun InjektRegistrar.registerInjectables() {
                addSingletonFactory { app }
                addSingletonFactory { NetworkHelper(app) }
                addSingletonFactory { Json { ignoreUnknownKeys = true; isLenient = true } }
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
                invoke.reject("This extension needs an unsupported host API: ${error.message.orEmpty()}")
            } catch (error: Exception) {
                invoke.reject(error.cause?.message ?: error.message ?: "Extension command failed.")
            }
        }
    }

    private suspend fun dispatchCommand(args: JSONObject): Any {
        val command = args.getString("operation")
        if (command == "list") return extensions.list()
        val pkg = args.getString("packageName")
        when (command) {
            "install" -> {
                val installed = extensions.install(pkg, args.getString("address"), args.getString("signer"))
                pageCache.evictAll()
                return installed
            }
            "state" -> return extensions.state(pkg)
            "trust" -> return extensions.trust(pkg, args.getString("signer"))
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
            "browse" -> {
                val page = args.getInt("page")
                val query = args.getString("query")
                val list = if (query.isBlank()) source.getPopularManga(page)
                    else source.getSearchManga(page, query, source.getFilterList())
                mapOf("entries" to list.mangas.map { manga(pkg, source, it) },
                    "next" to if (list.hasNextPage) page + 1 else null)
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
                            "chapterNumber" to chapter.chapter_number.takeIf { it >= 0f },
                            "source" to mapOf("packageName" to pkg, "sourceId" to sourceId),
                        )
                    })
            }
            "open", "page" -> {
                val chapterUrl = args.getString("url")
                val key = itemId(pkg, sourceId, chapterUrl)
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
                    if (page.imageUrl == null) page.imageUrl = online.getImageUrl(page)
                    imageFile(online.getImage(page), 24L * 1024 * 1024)
                }
            }
            "cover" -> {
                val online = source as? HttpSource ?: error("This source does not provide HTTP covers.")
                val address = args.getString("url").toHttpUrlOrNull() ?: error("Invalid cover URL.")
                val request = Request.Builder().url(address).headers(online.headers).build()
                imageFile(online.client.newCall(request).awaitSuccess(), 2L * 1024 * 1024)
            }
            else -> error("Unknown extension operation.")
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

    private fun imageFile(response: Response, limit: Long): Map<String, String> = response.use {
        val body = it.body
        val file = File.createTempFile("image-", ".bin", images)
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
