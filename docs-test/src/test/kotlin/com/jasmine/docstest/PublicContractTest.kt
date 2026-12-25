package com.jasmine.docstest

import com.jasmine.feature.home.HomeDeepLinks
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class PublicContractTest {
    @Test
    fun registeredHomeDeepLinkCompilesAndParses() {
        assertNotNull(HomeDeepLinks.parse(HomeDeepLinks.ENTRY_URI))
        assertNull(HomeDeepLinks.parse("https://example.com/home"))
    }
}
