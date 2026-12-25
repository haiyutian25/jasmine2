package com.jasmine.data

import com.jasmine.core.common.AppError
import com.jasmine.core.common.AppResult
import com.jasmine.core.common.NetworkKind
import com.jasmine.data.remote.ApkDownloader
import com.jasmine.data.remote.toDownloadError
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.runTest
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.security.MessageDigest

/** 下载器的三条关键路径：下好、大小不符、校验不符。 */
class ApkDownloaderTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val server = MockWebServer()
    private val payload = ByteArray(4096) { index -> (index % 251).toByte() }

    @Before
    fun startServer() = runTest {
        server.start()
    }

    @After
    fun stopServer() = runTest {
        server.close()
    }

    private fun downloader() = ApkDownloader(
        client = OkHttpClient(),
        directory = folder.newFolder("updates"),
        errorMapper = { error -> error.toDownloadError() },
    )

    private fun sha256(bytes: ByteArray): String =
        MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }

    @Test
    fun verifiedApkIsSaved() = runTest {
        server.enqueue(MockResponse.Builder().body(okio.Buffer().write(payload)).build())
        var lastProgress = 0L

        val result = downloader().download(
            url = server.url("/app.apk").toString(),
            fileName = "app.apk",
            expectedSizeBytes = payload.size.toLong(),
            expectedSha256 = sha256(payload),
            onProgress = { downloaded, _ -> lastProgress = downloaded },
        )

        val file = (result as AppResult.Success).data
        assertTrue(file.exists())
        assertEquals(payload.size.toLong(), file.length())
        assertEquals(payload.size.toLong(), lastProgress)
    }

    @Test
    fun sizeMismatchDeletesTheFile() = runTest {
        server.enqueue(MockResponse.Builder().body(okio.Buffer().write(payload)).build())
        val directory = folder.newFolder("updates")

        val result = ApkDownloader(
            client = OkHttpClient(),
            directory = directory,
            errorMapper = { error -> error.toDownloadError() },
        ).download(
            url = server.url("/app.apk").toString(),
            fileName = "app.apk",
            expectedSizeBytes = payload.size + 1L,
            expectedSha256 = null,
            onProgress = { _, _ -> },
        )

        assertTrue(result is AppResult.Failure)
        assertTrue(directory.listFiles().isNullOrEmpty())
    }

    @Test
    fun checksumMismatchDeletesTheFile() = runTest {
        server.enqueue(MockResponse.Builder().body(okio.Buffer().write(payload)).build())
        val directory = folder.newFolder("updates")

        val result = ApkDownloader(
            client = OkHttpClient(),
            directory = directory,
            errorMapper = { error -> error.toDownloadError() },
        ).download(
            url = server.url("/app.apk").toString(),
            fileName = "app.apk",
            expectedSizeBytes = null,
            expectedSha256 = "0".repeat(64),
            onProgress = { _, _ -> },
        )

        assertTrue(result is AppResult.Failure)
        assertTrue(directory.listFiles().isNullOrEmpty())
    }

    @Test
    fun serverErrorIsMappedToNetworkFailure() = runTest {
        server.enqueue(MockResponse.Builder().code(500).build())

        val result = downloader().download(
            url = server.url("/app.apk").toString(),
            fileName = "app.apk",
            expectedSizeBytes = null,
            expectedSha256 = null,
            onProgress = { _, _ -> },
        )

        assertEquals(
            AppResult.Failure(AppError.Network(NetworkKind.SERVER_ERROR, 500)),
            result,
        )
    }

    @Test
    fun cancellingTheJobDeletesThePartialFile() = runBlocking {
        // 大一点的响应体，保证取消时还在搬运途中
        val big = ByteArray(4 * 1024 * 1024) { (it % 251).toByte() }
        server.enqueue(MockResponse.Builder().body(okio.Buffer().write(big)).build())
        val directory = folder.newFolder("updates")
        val downloader = ApkDownloader(
            client = OkHttpClient(),
            directory = directory,
            errorMapper = { error -> error.toDownloadError() },
        )

        val started = java.util.concurrent.CountDownLatch(1)
        val job = launch(Dispatchers.IO) {
            downloader.download(
                url = server.url("/app.apk").toString(),
                fileName = "app.apk",
                expectedSizeBytes = null,
                expectedSha256 = null,
                onProgress = { _, _ -> started.countDown() },
            )
        }
        // 等第一块数据真的落下来，再取消，确保取消发生在搬运途中
        assertTrue(started.await(10, java.util.concurrent.TimeUnit.SECONDS))
        job.cancel()
        job.join()

        assertTrue(directory.listFiles().isNullOrEmpty())
    }
}
