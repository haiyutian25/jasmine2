package com.jasmine.feature.home

import com.jasmine.domain.model.ChatCompactionSettings
import com.jasmine.domain.model.ChatContextUsage
import com.jasmine.domain.model.ChatModelProfile
import com.jasmine.domain.model.ChatUsageByCategory
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ContextUsageFormatTest {
    @Test
    fun automaticThresholdTracksTheSelectedWindowAndCapsFixedCounts() {
        val profile = ChatModelProfile(
            maxInputTokens = 128_000,
            contextLengths = listOf(64_000, 32_000, 200_000),
            defaultContextLength = 64_000,
        )
        assertEquals(57_600L, ChatCompactionSettings().triggerTokens(profile.effectiveContextSize))
        assertEquals(48_000L, ChatCompactionSettings(autoCompactThresholdPercent = 75).triggerTokens(profile.effectiveContextSize))
        val tokens = ChatCompactionSettings(autoCompactTokenLimit = 32_000)
        assertEquals(28_800L, tokens.triggerTokens(profile.copy(defaultContextLength = null).effectiveContextSize))
        assertEquals(32_000L, tokens.triggerTokens(null))
        assertNull(ChatCompactionSettings().triggerTokens(null))
        assertEquals(1L, ChatCompactionSettings(autoCompactThresholdPercent = 1).triggerTokens(50))
    }

    @Test
    fun tokenFormattingMatchesChatPrototype() {
        assertEquals("64K", formatCompactTokens(64_000))
        assertEquals("200K", formatCompactTokens(200_000))
        assertEquals("1M", formatCompactTokens(1_000_000))
        assertEquals("1.5M", formatCompactTokens(1_500_000))
        assertEquals("3.2K", formatCategoryTokens(3_200))
        assertEquals("21.2K", formatCategoryTokens(21_200))
        assertEquals("0.0K", formatCategoryTokens(0))
    }

    @Test
    fun contextUsagePercentUsesUsedOverSize() {
        val usage = ChatContextUsage(
            conversationId = "c1",
            lastTokens = 64_000,
            contextSize = 200_000,
            usageByCategory = ChatUsageByCategory(
                systemPrompt = 3_200,
                tools = 21_200,
                conversation = 27_800,
                mcp = 9_700,
                skills = 2_100,
            ),
        )
        assertEquals(32, contextUsagePercent(usage, null))
        assertEquals(0, contextUsagePercent(null, 200_000))
        assertNull(contextUsagePercent(null, 0))
        assertNull(contextUsagePercent(null, null))
        assertEquals(1.6, contextCategoryPercent(3_200, 200_000)!!, 0.01)
        assertEquals(10.6, contextCategoryPercent(21_200, 200_000)!!, 0.01)
        assertNull(contextCategoryPercent(3_200, null))
    }

    @Test
    fun categoryStylesMapFiveFieldsInPrototypeOrder() {
        val styles = contextCategoryStyles(
            ChatUsageByCategory(
                systemPrompt = 1,
                tools = 2,
                conversation = 3,
                mcp = 4,
                skills = 5,
            ),
        )
        assertEquals(
            listOf(
                R.string.context_system,
                R.string.context_tools,
                R.string.context_messages,
                R.string.context_connectors,
                R.string.context_skills,
            ),
            styles.map { it.label },
        )
        assertEquals(listOf(1L, 2L, 3L, 4L, 5L), styles.map { it.tokens })
    }

    @Test
    fun modelContextOptionsMatchSettingsAndKeepCustomValue() {
        assertEquals("128K", tokenLabel(128_000))
        assertEquals("300K", tokenLabel(300_000))
        assertEquals("1M", tokenLabel(1_000_000))
        assertEquals(MaxInputOptions, withCurrentOption(MaxInputOptions, 128_000))
        assertEquals(MaxInputOptions, withCurrentOption(MaxInputOptions, null))
        val custom = withCurrentOption(MaxInputOptions, 150_000)
        assertTrue(150_000L in custom)
        assertEquals(custom.sorted(), custom)
        assertEquals("4096", tokenLabel(4_096))
        assertEquals(4_096L, parseTokenLabel("4096"))
        assertEquals(128_000L, parseTokenLabel("128K"))
        assertEquals(2_000_000L, parseTokenLabel("2M"))
        assertEquals(null, parseTokenLabel("0"))
        assertEquals(null, parseTokenLabel("abc"))
    }
}
