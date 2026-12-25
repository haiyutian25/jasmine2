package com.jasmine.core.common

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.random.Random

class ResubscribePolicyTest {
    @Test
    fun policyValidatesInitialDelayAndCapsJitter() {
        assertThrows(IllegalArgumentException::class.java) {
            ResubscribePolicy(initialDelayMs = 0)
        }
        val policy = ResubscribePolicy(initialDelayMs = 100, maxDelayMs = 400, random = Random(7))
        assertTrue(policy.delayFor(0) in 75..125)
        assertTrue(policy.delayFor(10) <= 400)
    }

    @Test
    fun defaultOnlyRetriesTransientNetwork() {
        val shouldRetry = ResubscribePolicy.Default.shouldResubscribe
        assertTrue(shouldRetry(AppError.Network(NetworkKind.TIMEOUT)))
        assertFalse(shouldRetry(AppError.Network(NetworkKind.CLIENT_ERROR)))
        assertFalse(shouldRetry(AppError.Authentication(AuthReason.SESSION_EXPIRED)))
        assertFalse(shouldRetry(AppError.Permission()))
        assertFalse(shouldRetry(AppError.Business("B")))
        assertFalse(shouldRetry(AppError.Validation(emptyList())))
        assertFalse(shouldRetry(AppError.Database))
        assertFalse(shouldRetry(AppError.Unknown))
    }

    @Test
    fun maxRetriesMustBePositive() {
        assertThrows(IllegalArgumentException::class.java) {
            ResubscribePolicy(maxRetries = 0)
        }
        assertEquals(5, ResubscribePolicy.Default.maxRetries)
    }
}
