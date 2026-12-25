package com.jasmine.data

import com.jasmine.core.common.AppError
import com.jasmine.core.common.AuthReason
import com.jasmine.core.common.NetworkKind
import com.jasmine.core.logger.Logger
import com.jasmine.data.remote.HttpStatusException
import com.jasmine.data.remote.RemoteErrorMapper
import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.IOException
import java.net.SocketTimeoutException

class RemoteErrorMapperTest {
    private val logger = object : Logger {
        override fun warn(message: String) = Unit
        override fun error(message: String, throwable: Throwable?) = Unit
    }
    private val mapper = RemoteErrorMapper(logger)

    @Test
    fun protectedEndpoint401IsSessionExpiry() {
        assertEquals(
            AppError.Authentication(AuthReason.SESSION_EXPIRED),
            mapper.map(HttpStatusException(401)),
        )
    }

    @Test
    fun forbiddenIsPermissionAndNeverLogout() {
        assertEquals(AppError.Permission("HTTP_403"), mapper.map(HttpStatusException(403)))
    }

    @Test
    fun transientHttpCodesMapToTransientNetworkKinds() {
        assertEquals(AppError.Network(NetworkKind.TIMEOUT, 408), mapper.map(HttpStatusException(408)))
        assertEquals(AppError.Network(NetworkKind.RATE_LIMITED, 429), mapper.map(HttpStatusException(429)))
        assertEquals(AppError.Network(NetworkKind.SERVER_ERROR, 503), mapper.map(HttpStatusException(503)))
        assertEquals(AppError.Network(NetworkKind.TIMEOUT), mapper.map(SocketTimeoutException()))
    }

    @Test
    fun businessAndValidationAreNotRecastAsNetwork() {
        assertEquals(AppError.Business("HTTP_409"), mapper.map(HttpStatusException(409)))
        assertEquals(AppError.Business("STOCK_EMPTY"), mapper.map(HttpStatusException(422, "STOCK_EMPTY")))
        assertEquals(AppError.Network(NetworkKind.CLIENT_ERROR, 418), mapper.map(HttpStatusException(418)))
    }

    @Test
    fun unknownIoIsNetworkButUnclassifiedIsUnknown() {
        assertEquals(
            AppError.Network(NetworkKind.CONNECTION_FAILURE),
            mapper.map(IOException("socket")),
        )
        assertEquals(AppError.Unknown, mapper.map(IllegalStateException("bug")))
    }
}
