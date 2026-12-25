package com.jasmine.domain.usecase

import com.jasmine.core.common.AppError
import com.jasmine.core.common.AppResult
import com.jasmine.domain.fake.FakeSessionRepository
import com.jasmine.domain.model.SessionState
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class LoginUseCaseTest {
    @Test
    fun validationStopsBeforeRepository() = runTest {
        val repository = FakeSessionRepository()
        val result = LoginUseCase(repository)(" ", "123")
        val failure = result as AppResult.Failure
        val validation = failure.error as AppError.Validation
        assertEquals(2, validation.violations.size)
        assertTrue(repository.loginCalls.isEmpty())
    }

    @Test
    fun validCredentialsDelegateAndSessionChanges() = runTest {
        val repository = FakeSessionRepository()
        val result = LoginUseCase(repository)("demo", "demo")
        assertEquals(AppResult.Success(Unit), result)
        assertEquals(listOf("demo" to "demo"), repository.loginCalls)
        assertTrue(repository.sessionState.value is SessionState.Authenticated)
    }
}
