package com.jasmine.data

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import com.jasmine.core.common.AppResult
import com.jasmine.data.repository.CrashLogRepositoryImpl
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class CrashLogRepositoryTest {
    private val context: Context = ApplicationProvider.getApplicationContext()

    private fun repository() = CrashLogRepositoryImpl(context, Dispatchers.Unconfined)

    @Test
    fun capturedCrashIsListedWithFullDetails() {
        val repository = repository()
        File(context.filesDir, "crash_logs").deleteRecursively()
        val error = IllegalStateException("boom", IllegalArgumentException("cause"))

        repository.captureCrash(Thread.currentThread(), error, "snapshot line")

        val crashes = repository.listCrashes()
        assertEquals(1, crashes.size)
        val crash = crashes.single()
        assertEquals(Thread.currentThread().name, crash.threadName)
        assertEquals(IllegalStateException::class.java.name, crash.exceptionType)
        assertEquals("boom", crash.message)
        assertEquals("snapshot line", crash.logSnapshot)
        assertTrue(crash.stackTrace.contains("IllegalStateException: boom"))
        assertTrue(crash.stackTrace.contains("Caused by"))
        assertTrue(crash.device.contains("Android"))
    }

    @Test
    fun listIgnoresCorruptFilesAndSortsNewestFirst() {
        val directory = File(context.filesDir, "crash_logs")
        directory.deleteRecursively()
        directory.mkdirs()
        File(directory, "crash_1000_1.json").apply {
            writeText("""{"occurredAt":1000,"threadName":"a","exceptionType":"E1","message":"m"}""")
        }
        File(directory, "crash_2000_1.json").apply {
            writeText("""{"occurredAt":2000,"threadName":"b","exceptionType":"E2","message":"m"}""")
        }
        File(directory, "broken.json").writeText("not json")

        val crashes = repository().listCrashes()

        assertEquals(listOf("E2", "E1"), crashes.map { it.exceptionType })
    }

    @Test
    fun exportFailsWhenNoCrashRecords() {
        File(context.filesDir, "crash_logs").deleteRecursively()
        val result = runBlocking { repository().exportCrashes() }
        assertTrue(result is AppResult.Failure)
    }
}
