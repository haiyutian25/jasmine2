package com.jasmine.core.network.auth

import javax.inject.Qualifier

@Qualifier
@Retention(AnnotationRetention.BINARY)
annotation class PublicClient

@Qualifier
@Retention(AnnotationRetention.BINARY)
annotation class AuthenticatedClient

@Qualifier
@Retention(AnnotationRetention.BINARY)
annotation class RefreshClient

data class TokenSnapshot(val value: String, val generation: Long)

interface TokenProvider {
    fun currentToken(): TokenSnapshot?
}

sealed interface TokenRefreshResult {
    data class Refreshed(val token: TokenSnapshot) : TokenRefreshResult
    data object Rejected : TokenRefreshResult
    data class TransientFailure(val message: String) : TokenRefreshResult
}

interface TokenRefreshHandler {
    suspend fun refresh(requestToken: TokenSnapshot): TokenRefreshResult
}
