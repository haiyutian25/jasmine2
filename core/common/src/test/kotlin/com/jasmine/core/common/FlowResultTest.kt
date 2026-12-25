package com.jasmine.core.common

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test
import java.io.IOException

class FlowResultTest {
    @Test
    fun asAppResultMapsSuccessAndException() = runTest {
        val results = flow<Int> {
            emit(1)
            throw IOException("remote")
        }.asAppResult { AppError.Network(NetworkKind.CONNECTION_FAILURE) }.toList()
        assertEquals(
            listOf(AppResult.Success(1), AppResult.Failure(AppError.Network(NetworkKind.CONNECTION_FAILURE))),
            results,
        )
    }

    @Test
    fun asAppResultRethrowsCancellationAndError() = runTest {
        assertThrows(CancellationException::class.java) {
            kotlinx.coroutines.runBlocking {
                flow<Int> { throw CancellationException("cancel") }
                    .asAppResult { AppError.Unknown }
                    .toList()
            }
        }
        assertThrows(StackOverflowError::class.java) {
            kotlinx.coroutines.runBlocking {
                flow<Int> { throw StackOverflowError("fatal") }
                    .asAppResult { AppError.Unknown }
                    .toList()
            }
        }
    }

    @Test
    fun resubscribeOnlyTransientNetworkAndStopsAtLimit() = runTest {
        val policy = ResubscribePolicy(maxRetries = 2)
        val results = flowOf(AppResult.Failure(AppError.Network(NetworkKind.TIMEOUT)))
            .resubscribeOnFailure(policy)
            .toList()
        assertEquals(3, results.size)
        assertEquals(
            listOf(AppResult.Failure(AppError.Authentication(AuthReason.SESSION_EXPIRED))),
            flowOf(AppResult.Failure(AppError.Authentication(AuthReason.SESSION_EXPIRED)))
                .resubscribeOnFailure(policy)
                .toList(),
        )
    }
}
