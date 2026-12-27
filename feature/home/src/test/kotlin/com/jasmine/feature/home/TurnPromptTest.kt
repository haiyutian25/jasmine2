package com.jasmine.feature.home

import org.junit.Assert.assertEquals
import org.junit.Test

class TurnPromptTest {
    @Test
    fun composerSendsNaturalLanguageAndSlashTextWithoutRewritingThem() {
        for (text in listOf("你好", "帮我画一个图表", "只用文字比较这两组数据", "/help 查一下用法")) {
            assertEquals(text, composerMessage(text, emptyList()))
        }
        assertEquals("[照片]\n整理成一张卡片", composerMessage(" 整理成一张卡片 ", listOf("照片")))
    }
}
