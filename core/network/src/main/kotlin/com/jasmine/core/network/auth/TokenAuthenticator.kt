package com.jasmine.core.network.auth

import android.os.Looper
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import okhttp3.Authenticator
import okhttp3.Request
import okhttp3.Response
import okhttp3.Route
import java.io.IOException
import javax.inject.Inject

class TokenAuthenticator @Inject constructor(
    private val tokenProvider: TokenProvider,
    private val refreshCoordinator: TokenRefreshCoordinator,
) : Authenticator {
    override fun authenticate(route: Route?, response: Response): Request? {
        val original = response.request
        val authorization = original.header("Authorization") ?: return null
        if (response.responseCount >= 2) return null
        check(Looper.myLooper() != Looper.getMainLooper()) {
            "Synchronous token refresh must not run on the main thread"
        }

        val requestValue = authorization.removePrefix("Bearer ")
        val current = tokenProvider.currentToken() ?: return null
        if (current.value != requestValue) return original.withToken(current.value)
        val requestToken = TokenSnapshot(requestValue, current.generation)

        val result = try {
            runBlocking {
                withTimeout(15_000) { refreshCoordinator.refresh(requestToken) }
            }
        } catch (e: TimeoutCancellationException) {
            throw IOException("Token refresh timed out", e)
        } catch (e: CancellationException) {
            throw e
        }

        return when (result) {
            is TokenRefreshResult.Refreshed -> original.withToken(result.token.value)
            TokenRefreshResult.Rejected -> null
            is TokenRefreshResult.TransientFailure -> throw IOException(result.message)
        }
    }

    private fun Request.withToken(value: String): Request = newBuilder()
        .header("Authorization", "Bearer $value")
        .build()

    private val Response.responseCount: Int
        get() = generateSequence(this) { it.priorResponse }.count()
}
