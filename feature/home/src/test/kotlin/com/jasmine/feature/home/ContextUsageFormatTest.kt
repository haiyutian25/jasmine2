package com.jasmine.feature.home

import com.jasmine.domain.model.ChatContextUsage
import com.jasmine.domain.model.ChatUsageByCategory
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ContextUsageFormatTest {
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
        assertEquals(listOf("系统提示词", "工具及子智能体", "对话消息", "连接器及 MCP", "技能"), styles.map { it.label })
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
