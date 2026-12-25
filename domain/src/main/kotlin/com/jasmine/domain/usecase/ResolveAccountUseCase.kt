package com.jasmine.domain.usecase

import com.jasmine.core.common.AppError
import com.jasmine.core.common.AppResult
import com.jasmine.core.common.AuthReason
import com.jasmine.domain.model.SessionState
import com.jasmine.domain.repository.SessionRepository
import javax.inject.Inject

class ResolveAccountUseCase @Inject constructor(
    private val sessionRepository: SessionRepository,
) {
    operator fun invoke(): AppResult<String> = when (val state = sessionRepository.sessionState.value) {
        is SessionState.Authenticated -> AppResult.Success(state.accountId)
        is SessionState.Unavailable -> AppResult.Failure(AppError.Database)
        else -> AppResult.Failure(AppError.Authentication(AuthReason.SESSION_EXPIRED))
    }
}
