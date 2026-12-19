package eu.kanade.tachiyomi.network

import android.content.Context
import android.util.Log
import android.webkit.WebSettings
import java.io.File
import java.util.concurrent.TimeUnit
import okhttp3.Cache
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Response

private const val FALLBACK_USER_AGENT =
    "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36"

class NetworkHelper(val context: Context) {
    private val prefs = context.getSharedPreferences("tetsuyomi_prefs", Context.MODE_PRIVATE)

    val systemDefaultUserAgent: String = runCatching {
        WebSettings.getDefaultUserAgent(context)
    }.getOrNull()?.takeIf { it.isNotBlank() } ?: FALLBACK_USER_AGENT

    @Volatile
    private var customUserAgent: String? = prefs.getString("custom_user_agent", null)?.takeIf { it.isNotBlank() }

    val defaultUserAgent: String
        get() = customUserAgent?.takeIf { it.isNotBlank() } ?: systemDefaultUserAgent

    fun setCustomUserAgent(ua: String?) {
        val cleaned = ua?.trim()?.takeIf { it.isNotBlank() }
        customUserAgent = cleaned
        prefs.edit().apply {
            if (cleaned == null) remove("custom_user_agent") else putString("custom_user_agent", cleaned)
        }.apply()
    }

    val cookieJar = AndroidCookieJar()

    val client: OkHttpClient = OkHttpClient.Builder()
        .cookieJar(cookieJar)
        .connectTimeout(30, TimeUnit.SECONDS)
        .readTimeout(30, TimeUnit.SECONDS)
        .writeTimeout(30, TimeUnit.SECONDS)
        .callTimeout(2, TimeUnit.MINUTES)
        .cache(Cache(File(context.cacheDir, "network_cache"), 5L * 1024 * 1024))
        .addInterceptor(UncaughtExceptionInterceptor())
        .addInterceptor(UserAgentInterceptor { defaultUserAgent })
        .addInterceptor(CloudflareInterceptor())
        .build()

    val cloudflareClient: OkHttpClient get() = client
}

private class UncaughtExceptionInterceptor : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response = try {
        chain.proceed(chain.request())
    } catch (error: RuntimeException) {
        Log.e("NetworkHelper", "Uncaught interceptor exception", error)
        val detail = error.message?.takeIf { it.isNotBlank() } ?: error.javaClass.simpleName
        throw java.io.IOException("Source request failed: $detail", error)
    }
}

private class UserAgentInterceptor(private val userAgentProvider: () -> String) : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        val request = chain.request()
        return chain.proceed(if (request.header("User-Agent") == null) {
            request.newBuilder().header("User-Agent", userAgentProvider()).build()
        } else request)
    }
}

private class CloudflareInterceptor : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        val response = chain.proceed(chain.request())
        if (response.header("cf-mitigated") == "challenge") {
            response.close()
            throw java.io.IOException("This source requires an interactive browser challenge. Open in WebView to continue.")
        }
        return response
    }
}
