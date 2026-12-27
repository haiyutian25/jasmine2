package com.jasmine.core.logger

interface Logger {
    fun warn(message: String)
    fun error(message: String, throwable: Throwable? = null)

    /** 把缓冲中的日志立刻刷到磁盘；崩溃前调用，避免进程被杀时丢日志。 */
    fun flush() = Unit
}
