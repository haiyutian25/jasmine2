package com.jasmine.data.repository

import android.content.ContentValues
import android.content.Context
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import androidx.annotation.RequiresApi
import com.jasmine.core.common.AppError
import com.jasmine.core.common.AppResult
import com.jasmine.core.common.IoDispatcher
import com.jasmine.core.logger.Logger
import com.jasmine.domain.model.AppLogFile
import com.jasmine.domain.model.AppLogKind
import com.jasmine.domain.repository.AppLogRepository
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import javax.inject.Inject
import javax.inject.Singleton

/**
 * 运行日志的本地入口：BqLog 把文本日志和压缩日志写在 `files/bqlog`，
 * 这里负责列出文件，并把它们解码合并成一份可读文本导出到下载目录。
 */
@Singleton
class AppLogRepositoryImpl @Inject constructor(
    @param:ApplicationContext private val context: Context,
    @IoDispatcher private val ioDispatcher: CoroutineDispatcher,
    private val logger: Logger,
) : AppLogRepository {
    override fun engineInfo(): String = logger.engineInfo()

    override fun listLogFiles(): List<AppLogFile> {
        val files = currentLogFiles() ?: return emptyList()
        return files.map(::toLogFile).sortedByDescending { it.modifiedAt }
    }

    override suspend fun exportLogs(): AppResult<String> = withContext(ioDispatcher) {
        val files = currentLogFiles()?.sortedBy { it.lastModified() }.orEmpty()
        if (files.isEmpty()) {
            return@withContext AppResult.Failure(
                AppError.Business(code = "APP_LOG_EMPTY", message = "暂无运行日志可导出"),
            )
        }
        val stamp = SimpleDateFormat("yyyyMMdd-HHmmss", Locale.US).format(Date())
        val fileName = "jasmine-runtime-logs-$stamp.txt"
        try {
            val content = buildExportContent(files)
            saveToDownloads(fileName, content)
            AppResult.Success(fileName)
        } catch (error: IOException) {
            AppResult.Failure(
                AppError.Business(
                    code = "APP_LOG_EXPORT_FAILED",
                    message = "导出失败：${error.message ?: "无法写入下载目录"}",
                ),
            )
        } catch (_: SecurityException) {
            AppResult.Failure(AppError.Permission("storage"))
        }
    }

    private fun currentLogFiles(): List<File>? {
        val directory = File(context.filesDir, LOG_DIRECTORY)
        return directory.listFiles { file -> file.isFile && isLogFile(file.name) }?.toList()
    }

    private fun isLogFile(name: String): Boolean =
        name.endsWith(".logcompr") || name.endsWith(".log")

    private fun toLogFile(file: File): AppLogFile = AppLogFile(
        name = file.name,
        kind = if (file.name.endsWith(".logcompr")) AppLogKind.COMPRESSED else AppLogKind.TEXT,
        sizeBytes = file.length(),
        modifiedAt = file.lastModified(),
    )

    private fun buildExportContent(files: List<File>): String = buildString {
        appendLine("茉莉 运行日志导出")
        appendLine("生成时间：${formatTime(System.currentTimeMillis())}")
        appendLine("应用版本：${appVersionName()}")
        appendLine("设备：${deviceLabel()}")
        appendLine("日志引擎：${engineInfo()}")
        appendLine("文件数量：${files.size}")
        files.forEachIndexed { index, file ->
            appendLine()
            appendLine("==================== 文件 #${index + 1}：${file.name} ====================")
            appendLine("大小：${file.length()} 字节 · 修改时间：${formatTime(file.lastModified())}")
            appendLine()
            append(if (file.name.endsWith(".logcompr")) decodeCompressed(file) else file.readText(Charsets.UTF_8))
            if (!endsWith("\n")) appendLine()
        }
    }

    private fun decodeCompressed(file: File): String {
        val builder = StringBuilder()
        var decoder: bq.tools.log_decoder? = null
        try {
            decoder = bq.tools.log_decoder(file.absolutePath)
            while (true) {
                val result = decoder.decode()
                if (result != bq.tools.log_decoder.appender_decode_result.success) {
                    if (result != bq.tools.log_decoder.appender_decode_result.eof) {
                        builder.appendLine("（解码中断：${result.name}）")
                    }
                    break
                }
                builder.appendLine(decoder.get_last_decoded_log_entry())
            }
        } catch (error: RuntimeException) {
            builder.appendLine("（解码失败：${error.message ?: "未知错误"}）")
        } finally {
            decoder?.close()
        }
        return builder.toString()
    }

    private fun saveToDownloads(fileName: String, content: String) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            saveViaMediaStore(fileName, content)
        } else {
            saveToPublicDownloads(fileName, content)
        }
    }

    @RequiresApi(Build.VERSION_CODES.Q)
    private fun saveViaMediaStore(fileName: String, content: String) {
        val resolver = context.contentResolver
        val values = ContentValues().apply {
            put(MediaStore.Downloads.DISPLAY_NAME, fileName)
            put(MediaStore.Downloads.MIME_TYPE, "text/plain")
            put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS)
            put(MediaStore.Downloads.IS_PENDING, 1)
        }
        val uri: Uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
            ?: throw IOException("无法创建下载文件")
        try {
            val stream = resolver.openOutputStream(uri) ?: throw IOException("无法打开下载文件")
            stream.use { it.write(content.toByteArray(Charsets.UTF_8)) }
            values.clear()
            values.put(MediaStore.Downloads.IS_PENDING, 0)
            resolver.update(uri, values, null, null)
        } catch (error: IOException) {
            resolver.delete(uri, null, null)
            throw error
        } catch (error: SecurityException) {
            resolver.delete(uri, null, null)
            throw error
        }
    }

    @Suppress("DEPRECATION")
    private fun saveToPublicDownloads(fileName: String, content: String) {
        val downloads = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
        if (!downloads.exists() && !downloads.mkdirs()) throw IOException("无法创建下载目录")
        val file = File(downloads, fileName)
        file.writeText(content, Charsets.UTF_8)
        MediaScannerConnection.scanFile(context, arrayOf(file.absolutePath), arrayOf("text/plain"), null)
    }

    private fun formatTime(timestamp: Long): String =
        SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.getDefault()).format(Date(timestamp))

    private fun appVersionName(): String = try {
        context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty()
    } catch (_: android.content.pm.PackageManager.NameNotFoundException) {
        ""
    }

    private fun deviceLabel(): String =
        "${Build.MANUFACTURER} ${Build.MODEL} · Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})"

    private companion object {
        const val LOG_DIRECTORY = "bqlog"
    }
}
