package com.lhzkml.wuziqi

import com.jasmine.feature.home.HomeDeepLinks
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class DeepLinkRegistryTest {
    @Test
    fun acceptsOnlyRegisteredCanonicalHomeTarget() {
        assertEquals(HomeDeepLinks.ENTRY_URI, DeepLinkRegistry.normalize(HomeDeepLinks.ENTRY_URI))
        assertNotNull(DeepLinkRegistry.resolve(HomeDeepLinks.ENTRY_URI))
    }

    @Test
    fun rejectsExternalQueryFragmentControlAndOversizedTargets() {
        assertNull(DeepLinkRegistry.normalize("https://example.com/home"))
        assertNull(DeepLinkRegistry.normalize("jasmine://app/home?debug=1"))
        assertNull(DeepLinkRegistry.normalize("jasmine://app/home#section"))
        assertNull(DeepLinkRegistry.normalize("jasmine://app/home\u0000"))
        assertNull(DeepLinkRegistry.normalize("jasmine://app/home" + "x".repeat(300)))
    }
}
