package com.jasmine.data.remote

import com.jasmine.core.common.AppError
import com.jasmine.core.common.AppResult
import com.jasmine.core.common.NetworkKind
import com.jasmine.core.common.safeCall
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.security.MessageDigest
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.ensureActive
import kotlin.coroutines.coroutineContext

/**
 * 把发布附带的安装包下载到给定目录。
 *
 * 边下边写，不把整个 APK 读进内存；下完先核大小、再核 SHA-256，
 * 任一项对不上就删掉文件并报错——半截或被换过的包不能交给安装器。
 *
 * 取消（协程被 cancel）同样会删掉没下完的文件：用户点「取消」之后，
 * 缓存里不该留着一个下次会被误当成完整包的残片。
 */
class ApkDownloader(
    private val client: OkHttpClient,
    private val directory: File,
    private val errorMapper: (Exception) -> AppError,
) {
    suspend fun download(
        url: String,
        fileName: String,
        expectedSizeBytes: Long?,
        expectedSha256: String?,
        onProgress: (downloadedBytes: Long, totalBytes: Long?) -> Unit,
    ): AppResult<File> {
        directory.mkdirs()
        val target = File(directory, fileName)
        val partial = File(directory, "$fileName.part")
        if (partial.exists()) partial.delete()

        // 下载用单独的客户端：共用的那个 callTimeout 只有 20 秒，十几兆的包在慢网下会被它掐断
        val downloadClient = client.newBuilder()
            .callTimeout(0, TimeUnit.MILLISECONDS)
            .readTimeout(DOWNLOAD_TIMEOUT_SECONDS, TimeUnit.SECONDS)
            .build()
        val request = Request.Builder().url(url).header("User-Agent", USER_AGENT).get().build()
        val call = downloadClient.newCall(request)

        try {
            // safeCall 会把异常收成 Failure，所以「失败要删文件」得看返回值，不能只靠 catch
            val result = safeCall(mapError = errorMapper, block = {
                val digest = MessageDigest.getInstance(SHA_256)
                call.execute().use { response ->
                    if (!response.isSuccessful) throw HttpStatusException(response.code)
                    val body = response.body
                    val total = body.contentLength().takeIf { it > 0 } ?: expectedSizeBytes
                    body.byteStream().use { input ->
                        partial.outputStream().use { output ->
                            copyCounting(input = input, output = output, digest = digest) { read ->
                                onProgress(read, total)
                            }
                        }
                    }
                }

                val size = partial.length()
                if (expectedSizeBytes != null && size != expectedSizeBytes) {
                    throw DownloadIntegrityException(
                        "下载不完整：得到 $size 字节，期望 $expectedSizeBytes 字节",
                    )
                }
                val actualSha = digest.digest().toHex()
                if (!expectedSha256.isNullOrBlank() &&
                    !actualSha.equals(expectedSha256, ignoreCase = true)
                ) {
                    throw DownloadIntegrityException("安装包校验失败：SHA-256 不匹配")
                }

                if (target.exists()) target.delete()
                if (!partial.renameTo(target)) {
                    throw DownloadStorageException("无法保存安装包到 ${target.absolutePath}")
                }
                target
            })
            if (result is AppResult.Failure) partial.delete()
            return result
        } catch (cancelled: CancellationException) {
            // 用户取消：中止请求并丢掉半截文件，别留下下次会被复用的残片
            call.cancel()
            partial.delete()
            throw cancelled
        }
    }

    /** 分块搬运，同时喂给摘要与进度回调；每块之前检查协程是否已被取消。 */
    private suspend fun copyCounting(
        input: InputStream,
        output: OutputStream,
        digest: MessageDigest,
        onProgress: (Long) -> Unit,
    ) {
        val buffer = ByteArray(BUFFER_BYTES)
        var read = 0L
        while (true) {
            coroutineContext.ensureActive()
            val count = input.read(buffer)
            if (count < 0) break
            output.write(buffer, 0, count)
            digest.update(buffer, 0, count)
            read += count
            onProgress(read)
        }
        output.flush()
    }

    private fun ByteArray.toHex(): String = joinToString(separator = "") { byte -> "%02x".format(byte) }

    companion object {
        private const val BUFFER_BYTES = 64 * 1024
        private const val SHA_256 = "SHA-256"
        private const val USER_AGENT = "Jasmine/update"

        /** 单次读超时；下载不设总时长上限，十几兆的包在慢网上可能要几分钟。 */
        private const val DOWNLOAD_TIMEOUT_SECONDS = 60L
    }
}

/** 一个目录里装过的安装包，安装完或取消之后顺手清掉。 */
object UpdateFiles {
    /**
     * 删掉缓存里所有安装包。
     *
     * 安装完成后调用：系统已经把包装进「下载/安装」流程，缓存里这份可以扔了；
     * 部分机型不会自己清理，留着只会一直占十几兆。
     */
    fun clear(directory: File) {
        directory.listFiles()?.forEach { file -> file.delete() }
    }
}

/**
 * 下载时的网络错误映射，与列表接口保持同一套口径。
 *
 * 下载特有的失败单独分类，别都归成「网络问题」——校验不匹配与写盘失败，
 * 用户和排查者看到的应该是不同的原因。
 */
internal fun Throwable.toDownloadError(): AppError = when (this) {
    is HttpStatusException -> when (statusCode) {
        429 -> AppError.Network(NetworkKind.RATE_LIMITED, 429)
        in 500..599 -> AppError.Network(NetworkKind.SERVER_ERROR, statusCode)
        else -> AppError.Network(NetworkKind.CLIENT_ERROR, statusCode)
    }
    // 大小或校验值对不上：内容确实是坏的，不是「网不好，重试一下」
    is DownloadIntegrityException -> AppError.Business(code = "UPDATE_INTEGRITY", message = message)
    // 写不进缓存：多半是空间不够
    is DownloadStorageException -> AppError.Business(code = "UPDATE_STORAGE", message = message)
    is java.net.SocketTimeoutException -> AppError.Network(NetworkKind.TIMEOUT)
    is IOException -> AppError.Network(NetworkKind.CONNECTION_FAILURE)
    else -> AppError.Unknown
}

/** 下到的内容与预期不符（大小或 SHA-256）。 */
internal class DownloadIntegrityException(message: String) : IOException(message)

/** 安装包写不到本地（空间不足、目录不可写）。 */
internal class DownloadStorageException(message: String) : IOException(message)
