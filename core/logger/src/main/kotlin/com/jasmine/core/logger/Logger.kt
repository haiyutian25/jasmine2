package com.jasmine.core.logger

interface Logger {
    /** 最细粒度日志，一般只在排查问题时打开。 */
    fun verbose(message: String, vararg args: Any?) = Unit

    /** 调试日志。 */
    fun debug(message: String, vararg args: Any?) = Unit

    /** 正常流程信息。 */
    fun info(message: String, vararg args: Any?) = Unit

    fun warn(message: String)

    /** 带格式化占位符（{}）的警告日志。 */
    fun warn(message: String, vararg args: Any?) = warn(message)

    fun error(message: String, throwable: Throwable? = null)

    /** 致命错误。 */
    fun fatal(message: String, throwable: Throwable? = null) = Unit

    /** 把缓冲中的日志立刻刷到磁盘；崩溃前调用，避免进程被杀时丢日志。 */
    fun flush() = Unit

    /** 最近日志的内存快照，用于异常上报。 */
    fun snapshot(): String = ""

    /** 日志引擎信息，展示在运行日志页。 */
    fun engineInfo(): String = "Android Log"
}
