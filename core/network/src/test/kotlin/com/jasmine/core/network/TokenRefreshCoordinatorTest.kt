package com.jasmine.core.network

import com.jasmine.core.network.auth.TokenProvider
import com.jasmine.core.network.auth.TokenRefreshCoordinator
import com.jasmine.core.network.auth.TokenRefreshHandler
import com.jasmine.core.network.auth.TokenRefreshResult
import com.jasmine.core.network.auth.TokenSnapshot
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.async
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import javax.inject.Provider

class TokenRefreshCoordinatorTest {
    @Test
    fun concurrentRefreshesShareSuccessResult() = runTest {
        val handler = FakeRefreshHandler()
        val coordinator = coordinator(handler)
        val request = TokenSnapshot("old", 7)

        val first = async { coordinator.refresh(request) }
        val second = async { coordinator.refresh(request) }
        runCurrent()
        handler.gate.complete(TokenRefreshResult.Refreshed(TokenSnapshot("new", 7)))
        advanceUntilIdle()

        assertEquals(1, handler.calls)
        assertEquals(TokenRefreshResult.Refreshed(TokenSnapshot("new", 7)), first.await())
        assertEquals(first.await(), second.await())
    }

    @Test
    fun concurrentRefreshesShareTransientFailure() = runTest {
        val handler = FakeRefreshHandler()
        val coordinator = coordinator(handler)
        val request = TokenSnapshot("old", 3)
        val first = async { coordinator.refresh(request) }
        val second = async { coordinator.refresh(request) }
        runCurrent()
        handler.gate.complete(TokenRefreshResult.TransientFailure("offline"))
        advanceUntilIdle()

        assertEquals(1, handler.calls)
        assertEquals(TokenRefreshResult.TransientFailure("offline"), first.await())
        assertEquals(first.await(), second.await())
    }

    @Test
    fun newerCurrentTokenSkipsRefresh() = runTest {
        val handler = FakeRefreshHandler()
        val provider = FakeTokenProvider(TokenSnapshot("already-new", 4))
        val coordinator = coordinator(handler, provider)
        val result = coordinator.refresh(TokenSnapshot("old", 4))
        assertEquals(TokenRefreshResult.Refreshed(TokenSnapshot("already-new", 4)), result)
        assertEquals(0, handler.calls)
    }

    private fun TestScope.coordinator(
        handler: FakeRefreshHandler,
        provider: TokenProvider = FakeTokenProvider(null),
    ) = TokenRefreshCoordinator(
        handlerProvider = Provider { handler },
        tokenProvider = provider,
        applicationScope = this,
        ioDispatcher = testScheduler.let { kotlinx.coroutines.test.StandardTestDispatcher(it) },
    )

    private class FakeTokenProvider(private val token: TokenSnapshot?) : TokenProvider {
        override fun currentToken(): TokenSnapshot? = token
    }

    private class FakeRefreshHandler : TokenRefreshHandler {
        val gate = CompletableDeferred<TokenRefreshResult>()
        var calls = 0
        override suspend fun refresh(requestToken: TokenSnapshot): TokenRefreshResult {
            calls++
            return gate.await()
        }
    }
}
