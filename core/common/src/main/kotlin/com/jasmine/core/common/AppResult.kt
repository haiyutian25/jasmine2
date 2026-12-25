package com.jasmine.core.common

sealed interface AppResult<out T> {
    data class Success<T>(val data: T) : AppResult<T>
    data class Failure(val error: AppError) : AppResult<Nothing>
}

enum class NetworkKind(val transient: Boolean) {
    NO_CONNECTIVITY(true),
    CONNECTION_FAILURE(true),
    TIMEOUT(true),
    RATE_LIMITED(true),
    SERVER_ERROR(true),
    CLIENT_ERROR(false),
    UNKNOWN(false),
}

enum class AuthReason { SESSION_EXPIRED, INVALID_CREDENTIALS }

data class FieldViolation(val field: String, val code: String, val message: String? = null)

sealed interface AppError {
    data class Network(val kind: NetworkKind, val httpCode: Int? = null) : AppError
    data class Authentication(val reason: AuthReason) : AppError
    data class Permission(val reason: String? = null) : AppError
    data class Business(val code: String, val message: String? = null) : AppError
    data class Validation(val violations: List<FieldViolation>) : AppError
    data object Database : AppError
    data object Unknown : AppError
}
