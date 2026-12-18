package eu.kanade.tachiyomi.util

import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.suspendCancellableCoroutine
import rx.Observable

suspend fun <T> Observable<T>.awaitSingle(): T = suspendCancellableCoroutine { continuation ->
    val subscription = toSingle().subscribe(continuation::resume, continuation::resumeWithException)
    continuation.invokeOnCancellation { subscription.unsubscribe() }
}
