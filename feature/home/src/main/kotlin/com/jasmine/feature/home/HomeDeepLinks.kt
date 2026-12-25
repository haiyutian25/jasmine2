package com.jasmine.feature.home

import java.net.URI

object HomeDeepLinks {
    const val ENTRY_URI = "jasmine://app/home"
    const val PATTERN = ENTRY_URI
    private const val MAX_LENGTH = 256

    fun parse(raw: String?): HomeRoute? {
        if (raw.isNullOrBlank() || raw.length > MAX_LENGTH || raw.any { it.isISOControl() }) return null
        val uri = runCatching { URI(raw) }.getOrNull() ?: return null
        return if (
            uri.scheme == "jasmine" && uri.host == "app" && uri.path == "/home" &&
            uri.query == null && uri.fragment == null && uri.userInfo == null
        ) HomeRoute else null
    }
}
