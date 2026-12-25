package com.jasmine.core.logger

interface Logger {
    fun warn(message: String)
    fun error(message: String, throwable: Throwable? = null)
}
