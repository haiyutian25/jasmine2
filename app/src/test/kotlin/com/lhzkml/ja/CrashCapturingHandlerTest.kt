package com.lhzkml.ja

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class CrashCapturingHandlerTest {
    @Test
    fun capturesThenDelegatesToPreviousHandler() {
        val events = mutableListOf<String>()
        val handler = CrashCapturingHandler(
            previous = Thread.UncaughtExceptionHandler { _, _ -> events += "previous" },
            onCrash = { thread, _ -> events += "capture:${thread.name}" },
        )
        val error = IllegalStateException("boom")

        handler.uncaughtException(Thread.currentThread(), error)

        assertEquals(listOf("capture:${Thread.currentThread().name}", "previous"), events)
    }

    @Test
    fun captureFailureStillDelegatesToPreviousHandler() {
        var delegated = false
        val handler = CrashCapturingHandler(
            previous = Thread.UncaughtExceptionHandler { _, _ -> delegated = true },
            onCrash = { _, _ -> throw IllegalStateException("capture failed") },
        )

        handler.uncaughtException(Thread.currentThread(), RuntimeException("crash"))

        assertTrue(delegated)
    }
}
