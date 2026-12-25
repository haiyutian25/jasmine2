package com.jasmine.domain.repository

import com.jasmine.core.common.AppResult
import com.jasmine.domain.model.SessionState
import kotlinx.coroutines.flow.StateFlow

interface SessionRepository {
    val sessionState: StateFlow<SessionState>
    suspend fun login(accountId: String, password: String): AppResult<Unit>
    suspend fun logout(): AppResult<Unit>
    suspend fun restoreSession(): AppResult<Unit>
}
