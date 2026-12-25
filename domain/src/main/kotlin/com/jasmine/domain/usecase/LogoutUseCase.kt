package com.jasmine.domain.usecase

import com.jasmine.core.common.AppResult
import com.jasmine.domain.repository.SessionRepository
import javax.inject.Inject

class LogoutUseCase @Inject constructor(
    private val sessionRepository: SessionRepository,
) {
    suspend operator fun invoke(): AppResult<Unit> = sessionRepository.logout()
}
