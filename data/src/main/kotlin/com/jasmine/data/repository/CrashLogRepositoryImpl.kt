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
import com.jasmine.domain.model.CrashReport
import com.jasmine.domain.repository.CrashLogRepository
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.withContext
import org.json.JSONException
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.concurrent.atomic.AtomicLong
import javax.inject.Inject
import javax.inject.Singleton

/**
 * 崩溃记录存放在应用私有目录 `files/crash_logs`，每次崩溃一个 JSON 文件；
 * 导出时合并成一份可读文本，写入手机公共下载目录。
 */
@Singleton
class CrashLogRepositoryImpl @Inject constructor(
    @param:ApplicationContext private val context: Context,
    @IoDispatcher private val ioDispatcher: CoroutineDispatcher,
) : CrashLogRepository {
    private val sequence = AtomicLong()

    override fun captureCrash(thread: Thread, throwable: Throwable, logSnapshot: String) {
        try {
            val directory = crashDirectory()
            val occurredAt = System.currentTimeMillis()
            val record = JSONObject().apply {
                put("occurredAt", occurredAt)
                put("threadName", thread.name)
                put("exceptionType", throwable.javaClass.name)
                put("message", throwable.message.orEmpty())
                put("stackTrace", throwable.stackTraceToString().take(MAX_STACK_TRACE_CHARS))
                put("appVersion", appVersionName())
                put("device", deviceLabel())
                put("logSnapshot", logSnapshot.take(MAX_LOG_SNAPSHOT_CHARS))
            }
            val file = File(directory, "crash_${occurredAt}_${sequence.incrementAndGet()}.json")
            file.writeText(record.toString(), Charsets.UTF_8)
            pruneOldReports(directory)
        } catch (_: IOException) {
            // 写盘失败只能放弃：崩溃采集不能阻断系统默认崩溃处理
        } catch (_: JSONException) {
            // 同上，忽略序列化异常
        }
    }

    override fun listCrashes(): List<CrashReport> = readReports(crashDirectory())

    override suspend fun exportCrashes(): AppResult<String> = withContext(ioDispatcher) {
        val reports = readReports(crashDirectory())
        if (reports.isEmpty()) {
            return@withContext AppResult.Failure(
                AppError.Business(code = "CRASH_LOG_EMPTY", message = "暂无崩溃日志可导出"),
            )
        }
        val stamp = SimpleDateFormat("yyyyMMdd-HHmmss", Locale.US).format(Date())
        val fileName = "jasmine-crash-logs-$stamp.txt"
        val content = buildExportText(reports)
        try {
            saveToDownloads(fileName, content)
            AppResult.Success(fileName)
        } catch (error: IOException) {
            AppResult.Failure(
                AppError.Business(
                    code = "CRASH_LOG_EXPORT_FAILED",
                    message = "导出失败：${error.message ?: "无法写入下载目录"}",
                ),
            )
        } catch (_: SecurityException) {
            AppResult.Failure(AppError.Permission("storage"))
        }
    }

    private fun crashDirectory(): File = File(context.filesDir, CRASH_DIRECTORY).apply { mkdirs() }

    private fun readReports(directory: File): List<CrashReport> {
        val files = directory.listFiles { file -> file.isFile && file.name.endsWith(".json") }
            ?: return emptyList()
        return files.mapNotNull(::parseReport).sortedByDescending { it.occurredAt }
    }

    private fun parseReport(file: File): CrashReport? {
        val json = try {
            JSONObject(file.readText(Charsets.UTF_8))
        } catch (_: IOException) {
            return null
        } catch (_: JSONException) {
            return null
        }
        val occurredAt = json.optLong("occurredAt", 0L)
        if (occurredAt <= 0L) return null
        return CrashReport(
            id = file.nameWithoutExtension,
            occurredAt = occurredAt,
            threadName = json.optString("threadName"),
            exceptionType = json.optString("exceptionType"),
            message = json.optString("message"),
            stackTrace = json.optString("stackTrace"),
            appVersion = json.optString("appVersion"),
            device = json.optString("device"),
            logSnapshot = json.optString("logSnapshot"),
        )
    }

    private fun pruneOldReports(directory: File) {
        val files = directory.listFiles { file -> file.isFile && file.name.endsWith(".json") }
            ?: return
        if (files.size <= MAX_REPORTS) return
        files.sortedBy { it.lastModified() }
            .take(files.size - MAX_REPORTS)
            .forEach { it.delete() }
    }

    private fun buildExportText(reports: List<CrashReport>): String = buildString {
        appendLine("茉莉 崩溃日志导出")
        appendLine("生成时间：${formatTime(System.currentTimeMillis())}")
        appendLine("应用版本：${appVersionName()}")
        appendLine("设备：${deviceLabel()}")
        appendLine("记录数量：${reports.size}")
        reports.forEachIndexed { index, report ->
            appendLine()
            appendLine("==================== 崩溃 #${index + 1} ====================")
            appendLine("时间：${formatTime(report.occurredAt)}")
            appendLine("线程：${report.threadName}")
            appendLine("异常：${report.exceptionType}")
            appendLine("消息：${report.message}")
            appendLine("应用版本：${report.appVersion}")
            appendLine("设备：${report.device}")
            appendLine("堆栈：")
            appendLine(report.stackTrace)
            if (report.logSnapshot.isNotBlank()) {
                appendLine()
                appendLine("最近运行日志快照：")
                appendLine(report.logSnapshot)
            }
        }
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

    private fun appVersionName(): String = try {
        context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty()
    } catch (_: android.content.pm.PackageManager.NameNotFoundException) {
        ""
    }

    private fun deviceLabel(): String =
        "${Build.MANUFACTURER} ${Build.MODEL} · Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})"

    private fun formatTime(timestamp: Long): String =
        SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.getDefault()).format(Date(timestamp))

    private companion object {
        const val CRASH_DIRECTORY = "crash_logs"
        const val MAX_REPORTS = 50
        const val MAX_STACK_TRACE_CHARS = 64_000
        const val MAX_LOG_SNAPSHOT_CHARS = 128_000
    }
}
