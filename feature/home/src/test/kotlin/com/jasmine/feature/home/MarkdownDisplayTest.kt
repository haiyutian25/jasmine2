package com.jasmine.feature.home

import androidx.activity.ComponentActivity
import androidx.compose.runtime.Composable
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import com.hrm.markdown.parser.MarkdownParserConfig
import com.hrm.markdown.renderer.Markdown
import com.hrm.markdown.renderer.MarkdownDefaults
import com.jasmine.core.designsystem.JasmineTheme
import org.junit.Rule
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "zh-rCN-w390dp-h844dp-xxhdpi")
class MarkdownDisplayTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    private fun render(md: String, streaming: Boolean = false) {
        compose.setContent {
            JasmineTheme { Markdown(markdown = markdownForDisplay(md), colors = MarkdownDefaults.material3Colors(), enableScroll = false, isStreaming = streaming, parserConfig = MarkdownParserConfig.LlmStreaming) }
        }
        compose.waitForIdle()
    }

    @Test
    fun duplicateInlineCode() {
        render("`code`\n\n`code`\n")
    }

    @Test
    fun repeatedListInlineCode() {
        render("- `code`\n- `code`\n")
    }

    @Test
    fun duplicateTableCells() {
        render("| A | B |\n| --- | --- |\n| `code` | `code` |\n")
    }

    @Test
    fun duplicateBlockquoteParagraphs() {
        render("> `code`\n>\n> `code`\n")
    }

    @Test
    fun duplicateParagraphsWithSuffix() {
        render("`code`\u200B\n\n`code`\u200C\n")
    }

    @Test
    fun duplicateParagraphsWithInlineMath() {
        render("\$x\$\n\n\$x\$\n")
    }

    @Test
    fun duplicateParagraphsWithBoldOnly() {
        render("**bold**\n\n**bold**\n")
    }

    @Test
    fun fullDemo() {
        render("# 一级标题\n\n## 二级标题\n\n**粗体** *斜体* ~~删除~~ `行内代码`\n\n```kotlin\nfun main() {}\n```\n\n> 引用\n\n- 列表项\n- [链接](https://example.com)\n- ![图片](https://example.com/a.png)\n\n| 列1 | 列2 |\n| --- | --- |\n| 值1 | 值2 |\n\n- [x] 任务\n\n---\n\n\$E = mc^2\$\n")
    }

    @Test
    fun markersKeepCodeBlocksAndHardBreaksIntact() {
        val source = "```kotlin\nval a = 1\nval b = 2\n```\n\n第一行  \n第二行\n"
        val display = markdownForDisplay(source)
        assertTrue(display.contains("```kotlin\nval a = 1\nval b = 2\n```"))
        assertTrue(display.contains("第一行"))
        assertTrue(display.contains("  \n"))
        assertTrue(!display.contains("val a = 1\u200B"))
    }

    @Test
    fun duplicateTablesDoNotCrash() {
        render("| A | B |\n| --- | --- |\n| `code` | `code` |\n\n| A | B |\n| --- | --- |\n| `code` | `code` |\n")
    }

    @Test
    fun documentCacheReusesParsedResult() {
        val source = "# 标题\n\n`code`"
        val first = MarkdownDocumentCache.prefetch(source)
        assertSame(first, MarkdownDocumentCache.prefetch(source))
        assertSame(first, MarkdownDocumentCache.get(source))
    }
}
