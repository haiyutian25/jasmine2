package com.jasmine.data.repository

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.longPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import com.jasmine.core.common.ApplicationScope
import com.jasmine.core.common.AppResult
import com.jasmine.core.common.safeCall
import com.jasmine.core.network.auth.TokenProvider
import com.jasmine.core.network.auth.TokenSnapshot
import com.jasmine.data.local.LocalErrorMapper
import com.jasmine.data.remote.DemoAuthDataSource
import com.jasmine.domain.model.SessionState
import com.jasmine.domain.repository.SessionRepository
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class SessionRepositoryImpl @Inject constructor(
    private val dataStore: DataStore<Preferences>,
    private val authDataSource: DemoAuthDataSource,
    private val accountCleanup: AccountCleanup,
    private val localErrorMapper: LocalErrorMapper,
    @ApplicationScope applicationScope: CoroutineScope,
) : SessionRepository, TokenProvider {
    private val mutex = Mutex()
    private val _sessionState = MutableStateFlow<SessionState>(SessionState.Loading(0))
    override val sessionState: StateFlow<SessionState> = _sessionState.asStateFlow()

    @Volatile
    private var token: String? = null

    init {
        applicationScope.launch { restoreSession() }
    }

    override fun currentToken(): TokenSnapshot? {
        val state = _sessionState.value as? SessionState.Authenticated ?: return null
        return token?.let { TokenSnapshot(it, state.generation) }
    }

    override suspend fun login(accountId: String, password: String): AppResult<Unit> = mutex.withLock {
        when (val result = authDataSource.authenticate(accountId, password)) {
            is AppResult.Failure -> result
            is AppResult.Success -> switchSession(result.data.accountId, result.data.token)
        }
    }

    override suspend fun logout(): AppResult<Unit> = mutex.withLock {
        invalidateSession(explicitLogout = true)
    }

    override suspend fun restoreSession(): AppResult<Unit> = mutex.withLock {
        when (val result = safeCall(localErrorMapper::map) { readStoredSession() }) {
            is AppResult.Failure -> {
                token = null
                _sessionState.value = SessionState.Unavailable(_sessionState.value.generation)
                result
            }
            is AppResult.Success -> {
                val stored = result.data
                val generation = stored.generation.coerceAtLeast(0)
                if (stored.accountId != null && stored.token != null) {
                    token = stored.token
                    _sessionState.value = SessionState.Authenticated(generation, stored.accountId)
                } else if (stored.accountId == null && stored.token == null) {
                    token = null
                    _sessionState.value = SessionState.Unauthenticated(generation)
                } else {
                    token = null
                    _sessionState.value = SessionState.Unavailable(generation)
                }
                AppResult.Success(Unit)
            }
        }
    }

    suspend fun onTokenRefreshed(request: TokenSnapshot, newToken: String): TokenSnapshot? = mutex.withLock {
        val state = _sessionState.value as? SessionState.Authenticated ?: return@withLock null
        if (state.generation != request.generation || token != request.value) return@withLock currentToken()
        when (safeCall(localErrorMapper::map) { persistSession(state.accountId, newToken, state.generation) }) {
            is AppResult.Success -> {
                token = newToken
                TokenSnapshot(newToken, state.generation)
            }
            is AppResult.Failure -> {
                token = null
                _sessionState.value = SessionState.Unavailable(state.generation)
                null
            }
        }
    }

    suspend fun onSessionExpired(requestGeneration: Long) {
        mutex.withLock {
            if (_sessionState.value.generation != requestGeneration) return@withLock
            invalidateSession(explicitLogout = false)
        }
    }

    private suspend fun switchSession(accountId: String, newToken: String): AppResult<Unit> {
        val previous = _sessionState.value as? SessionState.Authenticated
        val nextGeneration = _sessionState.value.generation + 1
        token = null
        _sessionState.value = SessionState.Loading(nextGeneration)
        if (previous != null) {
            when (val cleanup = accountCleanup.clearAccount(previous.accountId)) {
                is AppResult.Failure -> {
                    _sessionState.value = SessionState.Unavailable(nextGeneration)
                    return cleanup
                }
                is AppResult.Success -> Unit
            }
        }
        return when (val write = safeCall(localErrorMapper::map) {
            persistSession(accountId, newToken, nextGeneration)
        }) {
            is AppResult.Failure -> {
                _sessionState.value = SessionState.Unavailable(nextGeneration)
                write
            }
            is AppResult.Success -> {
                token = newToken
                _sessionState.value = SessionState.Authenticated(nextGeneration, accountId)
                AppResult.Success(Unit)
            }
        }
    }

    private suspend fun invalidateSession(explicitLogout: Boolean): AppResult<Unit> {
        val previous = _sessionState.value as? SessionState.Authenticated
        val nextGeneration = _sessionState.value.generation + 1
        token = null
        _sessionState.value = SessionState.Loading(nextGeneration)
        if (previous != null) {
            when (val cleanup = accountCleanup.clearAccount(previous.accountId)) {
                is AppResult.Failure -> {
                    _sessionState.value = SessionState.Unavailable(nextGeneration)
                    return cleanup
                }
                is AppResult.Success -> Unit
            }
        }
        return when (val write = safeCall(localErrorMapper::map) {
            persistSession(null, null, nextGeneration)
        }) {
            is AppResult.Failure -> {
                _sessionState.value = SessionState.Unavailable(nextGeneration)
                write
            }
            is AppResult.Success -> {
                _sessionState.value = SessionState.Unauthenticated(nextGeneration)
                AppResult.Success(Unit)
            }
        }
    }

    private suspend fun readStoredSession(): StoredSession {
        val preferences = dataStore.data.first()
        return StoredSession(
            accountId = preferences[ACCOUNT_ID],
            token = preferences[TOKEN],
            generation = preferences[GENERATION] ?: 0,
        )
    }

    private suspend fun persistSession(accountId: String?, sessionToken: String?, generation: Long) {
        dataStore.edit { preferences ->
            preferences[GENERATION] = generation
            if (accountId == null) preferences.remove(ACCOUNT_ID) else preferences[ACCOUNT_ID] = accountId
            if (sessionToken == null) preferences.remove(TOKEN) else preferences[TOKEN] = sessionToken
        }
    }

    private data class StoredSession(val accountId: String?, val token: String?, val generation: Long)

    private companion object {
        val ACCOUNT_ID = stringPreferencesKey("account_id")
        val TOKEN = stringPreferencesKey("session_token")
        val GENERATION = longPreferencesKey("session_generation")
    }
}
