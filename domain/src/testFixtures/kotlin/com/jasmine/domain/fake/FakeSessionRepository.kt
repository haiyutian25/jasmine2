package com.jasmine.domain.fake

import com.jasmine.core.common.AppResult
import com.jasmine.domain.model.SessionState
import com.jasmine.domain.repository.SessionRepository
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

class FakeSessionRepository : SessionRepository {
    private val _sessionState = MutableStateFlow<SessionState>(SessionState.Unauthenticated(1))
    override val sessionState: StateFlow<SessionState> = _sessionState.asStateFlow()

    val loginCalls = mutableListOf<Pair<String, String>>()
    var loginResult: AppResult<Unit>? = null
    var logoutResult: AppResult<Unit> = AppResult.Success(Unit)
    var restoreResult: AppResult<Unit> = AppResult.Success(Unit)

    override suspend fun login(accountId: String, password: String): AppResult<Unit> {
        loginCalls += accountId to password
        return loginResult ?: run {
            _sessionState.value = SessionState.Authenticated(_sessionState.value.generation + 1, accountId)
            AppResult.Success(Unit)
        }
    }

    override suspend fun logout(): AppResult<Unit> {
        if (logoutResult is AppResult.Success) {
            _sessionState.value = SessionState.Unauthenticated(_sessionState.value.generation + 1)
        }
        return logoutResult
    }

    override suspend fun restoreSession(): AppResult<Unit> = restoreResult

    fun emit(state: SessionState) {
        _sessionState.value = state
    }
}
