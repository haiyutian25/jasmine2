package com.jasmine.domain.model

/**
 * 一次未捕获异常留下的崩溃记录。
 *
 * 崩溃发生时同步写到应用私有目录，下次启动后在设置页展示，并可一键导出到下载目录。
 *
 * @property id 记录标识（对应持久化文件名）。
 * @property occurredAt 崩溃发生时间（epoch 毫秒）。
 * @property threadName 抛出异常的线程名。
 * @property exceptionType 异常类全名。
 * @property message 异常消息。
 * @property stackTrace 完整堆栈（含 cause 链）。
 * @property appVersion 崩溃时的应用版本名。
 * @property device 崩溃时的设备与系统信息。
 * @property logSnapshot 崩溃前最近一段运行日志（BqLog 内存快照），没有时为空。
 */
data class CrashReport(
    val id: String,
    val occurredAt: Long,
    val threadName: String,
    val exceptionType: String,
    val message: String,
    val stackTrace: String,
    val appVersion: String,
    val device: String,
    val logSnapshot: String = "",
)
