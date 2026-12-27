package com.jasmine.core.logger

import android.util.Log
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class AndroidLogger @Inject constructor() : Logger {
    private val bqLog: bq.log? = createBqLog()

    override fun verbose(message: String, vararg args: Any?) = write(Level.VERBOSE, message, args)

    override fun debug(message: String, vararg args: Any?) = write(Level.DEBUG, message, args)

    override fun info(message: String, vararg args: Any?) = write(Level.INFO, message, args)

    override fun warn(message: String) = write(Level.WARN, message, emptyArray())

    override fun warn(message: String, vararg args: Any?) = write(Level.WARN, message, args)

    override fun error(message: String, throwable: Throwable?) = writeErrorLike(Level.ERROR, message, throwable)

    override fun fatal(message: String, throwable: Throwable?) = writeErrorLike(Level.FATAL, message, throwable)

    override fun flush() {
        runCatching { bq.log.force_flush_all_logs() }
    }

    override fun snapshot(): String = runCatching {
        bqLog?.take_snapshot("localtime").orEmpty()
    }.getOrDefault("")

    override fun engineInfo(): String {
        if (bqLog == null) return "Android Log（BqLog 不可用，已回退）"
        return runCatching {
            "BqLog ${bq.log.get_version()} · recovery=${bq.log.get_recovery_capability()}"
        }.getOrDefault("BqLog")
    }

    private fun writeErrorLike(level: Level, message: String, throwable: Throwable?) {
        val sanitized = sanitize(message)
        val cause = throwable?.let { " [${it.javaClass.name}: ${sanitize(it.message.orEmpty())}]" }.orEmpty()
        write(level, "{}", arrayOf(sanitized + cause))
    }

    private fun write(level: Level, message: String, args: Array<out Any?>) {
        val sanitizedMessage = sanitize(message)
        val sanitizedArgs = args.map { arg -> if (arg is String) sanitize(arg) else arg }.toTypedArray()
        val logger = bqLog
        if (logger == null) {
            val text = formatFallback(sanitizedMessage, sanitizedArgs)
            Log.println(level.priority, TAG, text)
            return
        }
        if (sanitizedArgs.isEmpty()) {
            // 单参数传 "{}" 占位，避免消息里的花括号被当成格式占位符
            logSingle(logger, level, sanitizedMessage)
        } else {
            logFormatted(logger, level, sanitizedMessage, sanitizedArgs)
        }
    }

    private fun logSingle(logger: bq.log, level: Level, text: String) {
        when (level) {
            Level.VERBOSE -> logger.verbose("{}", text)
            Level.DEBUG -> logger.debug("{}", text)
            Level.INFO -> logger.info("{}", text)
            Level.WARN -> logger.warning("{}", text)
            Level.ERROR -> logger.error("{}", text)
            Level.FATAL -> logger.fatal("{}", text)
        }
    }

    private fun logFormatted(logger: bq.log, level: Level, template: String, args: Array<Any?>) {
        when (level) {
            Level.VERBOSE -> logger.verbose(template, *args)
            Level.DEBUG -> logger.debug(template, *args)
            Level.INFO -> logger.info(template, *args)
            Level.WARN -> logger.warning(template, *args)
            Level.ERROR -> logger.error(template, *args)
            Level.FATAL -> logger.fatal(template, *args)
        }
    }

    private fun formatFallback(template: String, args: Array<Any?>): String {
        if (args.isEmpty()) return template
        val builder = StringBuilder()
        var argIndex = 0
        var index = 0
        while (index < template.length) {
            if (argIndex < args.size && template.startsWith("{}", index)) {
                builder.append(args[argIndex]?.toString() ?: "null")
                argIndex++
                index += 2
            } else {
                builder.append(template[index])
                index++
            }
        }
        while (argIndex < args.size) {
            builder.append(' ').append(args[argIndex]?.toString() ?: "null")
            argIndex++
        }
        return builder.toString()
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

    private enum class Level(val priority: Int) {
        VERBOSE(Log.VERBOSE),
        DEBUG(Log.DEBUG),
        INFO(Log.INFO),
        WARN(Log.WARN),
        ERROR(Log.ERROR),
        FATAL(Log.ASSERT),
    }

    private companion object {
        const val TAG = "Jasmine"
        const val LOG_NAME = "jasmine"

        val LOG_CONFIG = """
            appenders_config.console.type=console
            appenders_config.console.time_zone=localtime
            appenders_config.console.levels=[all]
            appenders_config.text.type=text_file
            appenders_config.text.base_dir_type=0
            appenders_config.text.time_zone=localtime
            appenders_config.text.file_name=bqlog/jasmine_text
            appenders_config.text.levels=[all]
            appenders_config.text.max_file_size=2097152
            appenders_config.text.expire_time_days=7
            appenders_config.text.capacity_limit=8388608
            appenders_config.text.write_cache_size=65536
            appenders_config.text.enable_rolling_log_file=true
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
            snapshot.buffer_size=65536
            snapshot.levels=[all]
        """.trimIndent()
    }
}
