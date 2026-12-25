package com.jasmine.data.local

import android.database.SQLException
import com.jasmine.core.common.AppError
import com.jasmine.core.logger.Logger
import java.io.IOException
import javax.inject.Inject

class LocalErrorMapper @Inject constructor(
    private val logger: Logger,
) {
    fun map(exception: Exception): AppError {
        val error = when (exception) {
            is SQLException, is IOException -> AppError.Database
            else -> AppError.Unknown
        }
        logger.error("Local data source failure (${exception.javaClass.simpleName})", exception)
        return error
    }
}
