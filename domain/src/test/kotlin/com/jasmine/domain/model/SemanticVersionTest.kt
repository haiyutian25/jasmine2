package com.jasmine.domain.model

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** 版本比较：发布页刚上线、tag 带 v、预发布后缀这些情况都不能误报更新。 */
class SemanticVersionTest {
    @Test
    fun newerPatchIsAnUpdate() {
        assertTrue(isNewerSemanticVersion(latest = "1.0.1", current = "1.0.0"))
    }

    @Test
    fun sameVersionIsNotAnUpdate() {
        assertFalse(isNewerSemanticVersion(latest = "1.0.0", current = "1.0.0"))
    }

    @Test
    fun olderVersionIsNotAnUpdate() {
        assertFalse(isNewerSemanticVersion(latest = "0.9.9", current = "1.0.0"))
    }

    @Test
    fun majorAndMinorAreComparedBeforePatch() {
        assertTrue(isNewerSemanticVersion(latest = "2.0.0", current = "1.99.99"))
        assertFalse(isNewerSemanticVersion(latest = "1.1.9", current = "1.2.0"))
    }

    @Test
    fun stableReleaseIsNewerThanItsPrerelease() {
        assertTrue(isNewerSemanticVersion(latest = "1.0.0", current = "1.0.0-beta.2"))
        assertFalse(isNewerSemanticVersion(latest = "1.0.0-beta.2", current = "1.0.0"))
    }

    @Test
    fun prereleaseNumbersAreComparedNumerically() {
        assertTrue(isNewerSemanticVersion(latest = "1.0.0-beta.10", current = "1.0.0-beta.9"))
    }

    @Test
    fun invalidVersionsNeverReportAnUpdate() {
        assertFalse(isNewerSemanticVersion(latest = "", current = "1.0.0"))
        assertFalse(isNewerSemanticVersion(latest = "v1.2.0", current = "1.0.0"))
        assertFalse(isNewerSemanticVersion(latest = "1.2", current = "1.0.0"))
    }
}
