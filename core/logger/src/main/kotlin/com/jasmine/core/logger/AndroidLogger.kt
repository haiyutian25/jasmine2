package com.jasmine.core.logger

import android.util.Log
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class AndroidLogger @Inject constructor() : Logger {
    private val bqLog: bq.log? = createBqLog()

    override fun warn(message: String) {
        val sanitized = sanitize(message)
        val logger = bqLog
        if (logger != null) {
            logger.warning("{}", sanitized)
        } else {
            Log.w(TAG, sanitized)
        }
    }

    override fun error(message: String, throwable: Throwable?) {
        val sanitized = sanitize(message)
        val cause = throwable?.let { " [${it.javaClass.name}: ${sanitize(it.message.orEmpty())}]" }.orEmpty()
        val text = sanitized + cause
        val logger = bqLog
        if (logger != null) {
            logger.error("{}", text)
        } else {
            Log.e(TAG, text)
        }
    }

    override fun flush() {
        runCatching { bq.log.force_flush_all_logs() }
    }

    private fun sanitize(input: String): String = input
        .replace(Regex("(?i)(bearer\\s+)[a-z0-9._~+/=-]+"), "$1[REDACTED]")
        .replace(Regex("(?i)(token|password|authorization)=([^&\\s]+)"), "$1=[REDACTED]")
        .replace(Regex("\\b\\d{11,19}\\b"), "[REDACTED_NUMBER]")

    private fun createBqLog(): bq.log? = runCatching {
        // 原生信号崩溃时尽量把缓冲日志刷盘，配合 log.recovery 下次启动恢复
        bq.log.enable_auto_crash_handle()
        bq.log.create_log(LOG_NAME, LOG_CONFIG).takeIf { it.is_valid }
    }.getOrNull()

    private companion object {
        const val TAG = "Jasmine"
        const val LOG_NAME = "jasmine"

        val LOG_CONFIG = """
            appenders_config.console.type=console
            appenders_config.console.time_zone=localtime
            appenders_config.console.levels=[all]
            appenders_config.file.type=compressed_file
            appenders_config.file.base_dir_type=0
            appenders_config.file.file_name=bqlog/jasmine
            appenders_config.file.levels=[all]
            appenders_config.file.max_file_size=5242880
            appenders_config.file.expire_time_days=7
            appenders_config.file.capacity_limit=20971520
            appenders_config.file.write_cache_size=65536
            appenders_config.file.enable_rolling_log_file=true
            log.thread_mode=async
            log.buffer_size=32768
            log.recovery=true
            log.buffer_policy_when_full=block
            log.print_stack_levels=[error,fatal]
        """.trimIndent()
    }
}
