package com.jasmine.core.logger

import android.util.Log
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class AndroidLogger @Inject constructor() : Logger {
    override fun warn(message: String) {
        Log.w(TAG, sanitize(message))
    }

    override fun error(message: String, throwable: Throwable?) {
        val cause = throwable?.let { " [${it.javaClass.name}: ${sanitize(it.message.orEmpty())}]" }.orEmpty()
        Log.e(TAG, sanitize(message) + cause)
    }

    private fun sanitize(input: String): String = input
        .replace(Regex("(?i)(bearer\\s+)[a-z0-9._~+/=-]+"), "$1[REDACTED]")
        .replace(Regex("(?i)(token|password|authorization)=([^&\\s]+)"), "$1=[REDACTED]")
        .replace(Regex("\\b\\d{11,19}\\b"), "[REDACTED_NUMBER]")

    private companion object { const val TAG = "Jasmine" }
}
