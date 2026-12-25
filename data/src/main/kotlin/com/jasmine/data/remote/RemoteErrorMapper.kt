package com.jasmine.data.remote

import com.jasmine.core.common.AppError
import com.jasmine.core.common.AuthReason
import com.jasmine.core.common.NetworkKind
import com.jasmine.core.logger.Logger
import kotlinx.serialization.SerializationException
import java.io.IOException
import java.net.ConnectException
import java.net.SocketTimeoutException
import java.net.UnknownHostException
import javax.inject.Inject

class HttpStatusException(val statusCode: Int, val businessCode: String? = null) : IOException("HTTP $statusCode")

class RemoteErrorMapper @Inject constructor(
    private val logger: Logger,
) {
    fun map(exception: Exception): AppError {
        val error = when (exception) {
            is HttpStatusException -> when (exception.statusCode) {
                401 -> AppError.Authentication(AuthReason.SESSION_EXPIRED)
                403 -> AppError.Permission("HTTP_403")
                408 -> AppError.Network(NetworkKind.TIMEOUT, 408)
                429 -> AppError.Network(NetworkKind.RATE_LIMITED, 429)
                in 500..599 -> AppError.Network(NetworkKind.SERVER_ERROR, exception.statusCode)
                400, 404, 409, 422 -> AppError.Business(
                    exception.businessCode ?: "HTTP_${exception.statusCode}",
                )
                else -> AppError.Network(NetworkKind.CLIENT_ERROR, exception.statusCode)
            }
            is SocketTimeoutException -> AppError.Network(NetworkKind.TIMEOUT)
            is UnknownHostException -> AppError.Network(NetworkKind.NO_CONNECTIVITY)
            is ConnectException -> AppError.Network(NetworkKind.CONNECTION_FAILURE)
            is IOException -> AppError.Network(NetworkKind.CONNECTION_FAILURE)
            is SerializationException -> AppError.Unknown
            else -> AppError.Unknown
        }
        if (error is AppError.Unknown) {
            logger.error("Remote data source mapping failed", exception)
        }
        return error
    }
}
