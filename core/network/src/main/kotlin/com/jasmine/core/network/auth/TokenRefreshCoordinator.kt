package com.jasmine.core.network.auth

import com.jasmine.core.common.ApplicationScope
import com.jasmine.core.common.IoDispatcher
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.async
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import javax.inject.Inject
import javax.inject.Provider
import javax.inject.Singleton

@Singleton
class TokenRefreshCoordinator @Inject constructor(
    private val handlerProvider: Provider<TokenRefreshHandler>,
    private val tokenProvider: TokenProvider,
    @ApplicationScope private val applicationScope: CoroutineScope,
    @IoDispatcher private val ioDispatcher: CoroutineDispatcher,
) {
    private val mutex = Mutex()
    private var inFlight: InFlight? = null

    suspend fun refresh(requestToken: TokenSnapshot): TokenRefreshResult {
        tokenProvider.currentToken()?.let { current ->
            if (current.generation == requestToken.generation && current.value != requestToken.value) {
                return TokenRefreshResult.Refreshed(current)
            }
        }

        val deferred = mutex.withLock {
            inFlight?.takeIf { it.key == requestToken.key }?.deferred
                ?: applicationScope.async(ioDispatcher) {
                    handlerProvider.get().refresh(requestToken)
                }.also { inFlight = InFlight(requestToken.key, it) }
        }

        return try {
            deferred.await()
        } finally {
            mutex.withLock {
                if (inFlight?.deferred === deferred && deferred.isCompleted) inFlight = null
            }
        }
    }

    private val TokenSnapshot.key: String get() = "$value@$generation"

    private data class InFlight(
        val key: String,
        val deferred: Deferred<TokenRefreshResult>,
    )
}
