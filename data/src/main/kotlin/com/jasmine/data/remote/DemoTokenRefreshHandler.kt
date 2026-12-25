package com.jasmine.data.remote

import com.jasmine.core.common.AppResult
import com.jasmine.core.common.IoDispatcher
import com.jasmine.core.common.safeCall
import com.jasmine.core.network.auth.RefreshClient
import com.jasmine.core.network.auth.TokenRefreshHandler
import com.jasmine.core.network.auth.TokenRefreshResult
import com.jasmine.core.network.auth.TokenSnapshot
import com.jasmine.data.repository.SessionRepositoryImpl
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import java.util.UUID
import javax.inject.Inject

class DemoTokenRefreshHandler @Inject constructor(
    @RefreshClient private val refreshClient: OkHttpClient,
    @ItemBaseUrl private val baseUrl: String,
    @IoDispatcher private val ioDispatcher: CoroutineDispatcher,
    private val remoteErrorMapper: RemoteErrorMapper,
    private val sessionRepository: SessionRepositoryImpl,
) : TokenRefreshHandler {
    override suspend fun refresh(requestToken: TokenSnapshot): TokenRefreshResult = withContext(ioDispatcher) {
        when (val result = requestRefresh()) {
            is AppResult.Failure -> TokenRefreshResult.TransientFailure(
                "Token refresh did not invalidate the session: ${result.error}",
            )
            is AppResult.Success -> when (result.data) {
                RefreshOutcome.REJECTED -> {
                    sessionRepository.onSessionExpired(requestToken.generation)
                    TokenRefreshResult.Rejected
                }
                RefreshOutcome.ACCEPTED -> {
                    val refreshed = sessionRepository.onTokenRefreshed(
                        requestToken,
                        "demo-token-${UUID.randomUUID()}",
                    )
                    refreshed?.let(TokenRefreshResult::Refreshed) ?: TokenRefreshResult.Rejected
                }
            }
        }
    }

    private fun requestRefresh(): AppResult<RefreshOutcome> = safeCall(remoteErrorMapper::map) {
        val request = Request.Builder().url("${baseUrl}posts/1").build()
        refreshClient.newCall(request).execute().use { response ->
            when {
                response.code == 401 -> RefreshOutcome.REJECTED
                !response.isSuccessful -> throw HttpStatusException(response.code)
                else -> RefreshOutcome.ACCEPTED
            }
        }
    }

    private enum class RefreshOutcome { ACCEPTED, REJECTED }
}
