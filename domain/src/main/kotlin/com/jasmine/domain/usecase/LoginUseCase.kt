package com.jasmine.domain.usecase

import com.jasmine.core.common.AppError
import com.jasmine.core.common.AppResult
import com.jasmine.core.common.FieldViolation
import com.jasmine.domain.repository.SessionRepository
import javax.inject.Inject

class LoginUseCase @Inject constructor(
    private val sessionRepository: SessionRepository,
) {
    suspend operator fun invoke(accountId: String, password: String): AppResult<Unit> {
        val violations = buildList {
            if (accountId.isBlank()) add(FieldViolation("accountId", "REQUIRED"))
            if (password.length < 4) add(FieldViolation("password", "TOO_SHORT"))
        }
        if (violations.isNotEmpty()) return AppResult.Failure(AppError.Validation(violations))
        return sessionRepository.login(accountId.trim(), password)
    }
}
