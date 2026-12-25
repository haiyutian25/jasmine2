package com.jasmine.data.remote

import com.jasmine.core.common.AppError
import com.jasmine.core.common.AppResult
import com.jasmine.core.common.AuthReason
import com.jasmine.core.common.safeCall
import javax.inject.Inject

data class AuthDto(val accountId: String, val token: String)

class DemoAuthDataSource @Inject constructor(
    private val errorMapper: RemoteErrorMapper,
) {
    suspend fun authenticate(accountId: String, password: String): AppResult<AuthDto> {
        if (accountId != DEMO_ACCOUNT || password != DEMO_PASSWORD) {
            return AppResult.Failure(AppError.Authentication(AuthReason.INVALID_CREDENTIALS))
        }
        return safeCall(errorMapper::map) { AuthDto(accountId, "demo-token") }
    }

    companion object {
        const val DEMO_ACCOUNT = "demo"
        const val DEMO_PASSWORD = "demo"
    }
}
