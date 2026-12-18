package eu.kanade.tachiyomi.network

import android.content.Context
import java.util.concurrent.TimeUnit
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Response

class NetworkHelper(val context: Context) {
    val defaultUserAgent: String = "Rustayomi/0.1"
    val cookieJar = AndroidCookieJar()
    val client: OkHttpClient = OkHttpClient.Builder()
        .cookieJar(cookieJar)
        .connectTimeout(15, TimeUnit.SECONDS)
        .callTimeout(45, TimeUnit.SECONDS)
        .addInterceptor(UncaughtExceptionInterceptor())
        .addInterceptor(UserAgentInterceptor(defaultUserAgent))
        .addInterceptor(CloudflareInterceptor())
        .build()
    val cloudflareClient: OkHttpClient get() = client
}

private class UncaughtExceptionInterceptor : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response = try {
        chain.proceed(chain.request())
    } catch (error: RuntimeException) {
        throw java.io.IOException("Source request failed.", error)
    }
}

private class UserAgentInterceptor(private val userAgent: String) : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        val request = chain.request()
        return chain.proceed(if (request.header("User-Agent") == null) {
            request.newBuilder().header("User-Agent", userAgent).build()
        } else request)
    }
}

private class CloudflareInterceptor : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        val response = chain.proceed(chain.request())
        if (response.header("cf-mitigated") == "challenge") {
            response.close()
            throw java.io.IOException("This source requires an interactive browser challenge.")
        }
        return response
    }
}
