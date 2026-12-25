package com.jasmine.core.common

import kotlinx.coroutines.CancellationException

inline fun <T> safeCall(mapError: (Exception) -> AppError, block: () -> T): AppResult<T> =
    try {
        AppResult.Success(block())
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        AppResult.Failure(mapError(e))
    }
