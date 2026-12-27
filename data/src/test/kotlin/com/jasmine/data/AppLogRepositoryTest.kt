package com.jasmine.data

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import com.jasmine.core.common.AppResult
import com.jasmine.core.logger.Logger
import com.jasmine.data.repository.AppLogRepositoryImpl
import com.jasmine.domain.model.AppLogKind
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
class AppLogRepositoryTest {
    private val context: Context = ApplicationProvider.getApplicationContext()
    private val logger = object : Logger {
        override fun warn(message: String) = Unit
        override fun error(message: String, throwable: Throwable?) = Unit
        override fun engineInfo(): String = "BqLog test"
    }

    private fun repository() = AppLogRepositoryImpl(context, Dispatchers.Unconfined, logger)

    @Test
    fun listsTextAndCompressedLogFilesNewestFirst() {
        val directory = File(context.filesDir, "bqlog")
        directory.deleteRecursively()
        directory.mkdirs()
        val text = File(directory, "jasmine_text_20261227_1.log").apply {
            writeText("hello\n")
            setLastModified(1_000L)
        }
        val compressed = File(directory, "jasmine_20261227_1.logcompr").apply {
            writeBytes(byteArrayOf(1, 2, 3))
            setLastModified(2_000L)
        }
        File(directory, "notes.tmp").writeText("ignored")

        val files = repository().listLogFiles()

        assertEquals(2, files.size)
        assertEquals(compressed.name, files[0].name)
        assertEquals(AppLogKind.COMPRESSED, files[0].kind)
        assertEquals(text.name, files[1].name)
        assertEquals(AppLogKind.TEXT, files[1].kind)
        assertEquals("BqLog test", repository().engineInfo())
    }

    @Test
    fun exportFailsWhenNoLogFiles() {
        File(context.filesDir, "bqlog").deleteRecursively()
        val result = runBlocking { repository().exportLogs() }
        assertTrue(result is AppResult.Failure)
    }
}
