package com.jasmine.core.common

import kotlinx.coroutines.CancellationException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException

class SafeCallTest {
    @Test
    fun ordinaryExceptionIsMapped() {
        val result = safeCall({ AppError.Database }) { throw IOException("disk") }
        assertEquals(AppResult.Failure(AppError.Database), result)
    }

    @Test
    fun cancellationIsRethrown() {
        assertThrows(CancellationException::class.java) {
            safeCall({ AppError.Unknown }) { throw CancellationException("cancel") }
        }
    }

    @Test
    fun errorIsRethrown() {
        val result = assertThrows(OutOfMemoryError::class.java) {
            safeCall({ AppError.Unknown }) { throw OutOfMemoryError("fatal") }
        }
        assertTrue(result.message!!.contains("fatal"))
    }
}
