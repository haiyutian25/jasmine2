package com.lhzkml.wuziqi

import com.jasmine.feature.home.HomeDeepLinks
import com.jasmine.feature.home.HomeRoute

internal object DeepLinkRegistry {
    fun normalize(raw: String): String? = HomeDeepLinks.parse(raw)?.let { HomeDeepLinks.ENTRY_URI }

    fun resolve(normalized: String): HomeRoute? = HomeDeepLinks.parse(normalized)
}
