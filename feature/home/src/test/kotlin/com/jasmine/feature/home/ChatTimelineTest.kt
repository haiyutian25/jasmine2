package com.jasmine.feature.home

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import com.jasmine.core.designsystem.JasmineTheme
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "zh-rCN-w390dp-h780dp-xxhdpi")
class ChatTimelineTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    private fun show(card: ChatToolCardUi) {
        compose.setContent {
            JasmineTheme {
                Column(Modifier.padding(12.dp)) {
                    ChatToolEventRow(card, onCopyResult = {})
                }
            }
        }
    }

    private fun tool(
        name: String,
        arguments: String,
        output: String? = null,
        status: ToolStatus = ToolStatus.SUCCEEDED,
        durationMs: Long? = 700,
    ) = ChatToolCardUi(
        callId = "call",
        name = name,
        arguments = arguments,
        status = status,
        output = output,
        durationMs = durationMs,
    )

    @Test
    fun linuxCommandFinishesCollapsedAndCanBeOpenedWhileReplyStreams() {
        val sending = HomeReducer.reduce(HomeUiState(), HomeMutation.ChatSendStarted(1, 2, "查看目录"))
        val purpose = "确认当前工作目录。"
        val started = HomeMutation.ChatToolStarted(2, "cmd", "linux_shell", """{"command":"pwd","purpose":"$purpose"}""")
        val state = mutableStateOf(HomeReducer.reduce(sending, started))
        compose.setContent {
            JasmineTheme { ChatAssistantTimeline(state.value.messages.last(), onCopyResult = {}) }
        }
        compose.onNodeWithText("正在运行命令…").assertIsDisplayed()
        compose.onNodeWithText(purpose).assertIsDisplayed()
        val output = "exit_code=0\n/root"
        compose.runOnIdle {
            val result = HomeMutation.ChatToolFinished(2, "cmd", output, false, false, 300)
            state.value = HomeReducer.reduce(state.value, result)
        }
        compose.onNodeWithText("pwd").assertIsDisplayed()
        compose.onNodeWithText(purpose).assertIsDisplayed()
        compose.onNodeWithText("0.3s").assertIsDisplayed()
        compose.onNodeWithText("$ pwd").assertDoesNotExist()
        compose.onNodeWithText(output).assertDoesNotExist()
        compose.onNodeWithText(purpose).performClick()
        compose.onNodeWithText("$ pwd").assertIsDisplayed()
        compose.runOnIdle { state.value = HomeReducer.reduce(state.value, HomeMutation.ChatCompleted(2)) }
        compose.onNodeWithText(purpose).assertIsDisplayed()
        compose.onNodeWithText(output).assertIsDisplayed()
        compose.onNodeWithText("运行命令").performClick()
        compose.onNodeWithText(purpose).assertIsDisplayed()
        compose.onNodeWithText(output).assertDoesNotExist()
    }

    @Test
    fun completedTerminalDetailIsCollapsedUntilTapped() {
        show(tool("run_command", """{"command":"python example.py"}""", "0.2"))
        compose.onNodeWithText("运行命令").assertIsDisplayed()
        compose.onNodeWithText("python example.py").assertIsDisplayed()
        compose.onNodeWithText("$ python example.py").assertDoesNotExist()
        compose.onNodeWithText("运行命令").performClick()
        compose.onNodeWithText("$ python example.py").assertIsDisplayed()
        compose.onNodeWithText("成功").assertIsDisplayed()
        compose.onNodeWithText("0.2").assertIsDisplayed()
        compose.onNodeWithText("0.7s").assertIsDisplayed()
        compose.onNodeWithText("运行命令").performClick()
        compose.onNodeWithText("$ python example.py").assertDoesNotExist()
    }

    @Test
    fun pythonAndTestUseTerminalCodeBlocks() {
        show(tool("python_execute", """{"code":"print(1 + 2)"}""", "3", durationMs = 1200))
        compose.onNodeWithText("运行 Python 脚本").assertIsDisplayed()
        compose.onNodeWithText("analysis.py").assertIsDisplayed()
        compose.onNodeWithText("print(1 + 2)").assertIsDisplayed()
        compose.onNodeWithText("3").assertIsDisplayed()
        compose.onNodeWithText("1.2s").assertIsDisplayed()
    }

    @Test
    fun writeFileShowsCallAndContentPreview() {
        show(tool("write_file", """{"path":"usage.md","content":"# growth 用法\n\ngrowth(120, 100)"}"""))
        compose.onNodeWithText("写入文件").assertIsDisplayed()
        compose.onNodeWithText("usage.md").assertIsDisplayed()
        compose.onNodeWithText("write_file(\"usage.md\", content)").assertIsDisplayed()
        compose.onNodeWithText("# growth 用法\n\ngrowth(120, 100)").assertIsDisplayed()
    }

    @Test
    fun editShowsDiffCountsAndColoredLines() {
        show(
            tool(
                "edit_file",
                """{"file_path":"demo/growth.py","old_string":"return (now - prev) / prev","new_string":"return (now - prev) / prev * 100"}""",
            ),
        )
        compose.onNodeWithText("修改 growth.py").assertIsDisplayed()
        compose.onNodeWithText("+1").assertIsDisplayed()
        compose.onNodeWithText("−1").assertIsDisplayed()
        compose.onNodeWithText("- return (now - prev) / prev").assertIsDisplayed()
        compose.onNodeWithText("+ return (now - prev) / prev * 100").assertIsDisplayed()
    }

    @Test
    fun skillShowsDescriptionBlock() {
        show(
            tool(
                "load_skill",
                """{"skill":"frontend-design","description":"使用设计规范检查布局和配色。"}""",
            ),
        )
        compose.onNodeWithText("使用 frontend-design").assertIsDisplayed()
        compose.onNodeWithText("Skill").assertIsDisplayed()
        compose.onNodeWithText("使用 frontend-design").performClick()
        compose.onNodeWithText("/frontend-design").assertIsDisplayed()
        compose.onNodeWithText("使用设计规范检查布局和配色。").assertIsDisplayed()
    }

    @Test
    fun mcpPanelSwitchesBetweenResultArgumentsAndJson() {
        val output = """{"rows":[{"day":"2025-06-16","new_users":120},{"day":"2025-06-15","new_users":100}]}"""
        show(
            tool(
                "mcp__supabase__execute_sql",
                """{"query":"SELECT day, new_users FROM daily_users"}""",
                output,
            ),
        )
        compose.onNodeWithText("Supabase").assertIsDisplayed()
        compose.onNodeWithText("MCP").assertIsDisplayed()
        compose.onNodeWithText("Supabase").performClick()
        compose.onNodeWithText("supabase.execute_sql").assertIsDisplayed()
        compose.onNodeWithText("2 行").assertIsDisplayed()
        compose.onNodeWithText("2025-06-16").assertIsDisplayed()
        compose.onNodeWithText("120").assertIsDisplayed()
        compose.onNodeWithText("调用参数").performClick()
        compose.onNodeWithText("SELECT day, new_users FROM daily_users", substring = true).assertIsDisplayed()
        compose.onNodeWithText("JSON").performClick()
        compose.onNodeWithText("2025-06-15", substring = true).assertIsDisplayed()
    }

    @Test
    fun webSearchShowsClickableSources() {
        val output = """{"results":[{"title":"Model Context Protocol","url":"https://modelcontextprotocol.io/docs","description":"MCP"}]}"""
        show(tool("web_search", """{"query":"MCP vs Skills"}""", output, durationMs = 1300))
        compose.onNodeWithText("搜索了 1 个来源").assertIsDisplayed()
        compose.onNodeWithText("1.3s").assertIsDisplayed()
        compose.onNodeWithText("搜索词　MCP vs Skills").assertIsDisplayed()
        compose.onNodeWithText("Model Context Protocol").assertIsDisplayed()
        compose.onNodeWithText("modelcontextprotocol.io").assertIsDisplayed()
    }

    @Test
    fun failedCommandShowsStatusWithDetailsCollapsed() {
        show(tool("run_command", """{"command":"false"}""", "failed", ToolStatus.FAILED, durationMs = null))
        compose.onNodeWithText("运行命令").assertIsDisplayed()
        compose.onNodeWithText("✕").assertIsDisplayed()
        compose.onNodeWithText("failed").assertDoesNotExist()
        compose.onNodeWithText("运行命令").performClick()
        compose.onNodeWithText("失败").assertIsDisplayed()
        compose.onNodeWithText("failed").assertIsDisplayed()
    }

    @Test
    fun expandedDetailPushesFollowingEventBelowInsteadOfOverlapping() {
        val message = ChatMessageUi(
            id = 1,
            role = com.jasmine.domain.model.ChatRole.ASSISTANT,
            toolCards = listOf(
                tool("run_command", """{"command":"python example.py"}""", "0.2"),
                tool("python_execute", """{"code":"print(3)"}""", "3"),
            ),
            isStreaming = false,
        )
        compose.setContent {
            JasmineTheme {
                Column(Modifier.padding(12.dp)) {
                    ChatAssistantTimeline(message, onCopyResult = {})
                }
            }
        }
        compose.onNodeWithText("运行命令").performClick()
        val detailBounds = compose.onNodeWithText("$ python example.py").fetchSemanticsNode().boundsInRoot
        val nextHeaderBounds = compose.onNodeWithText("运行 Python 脚本").fetchSemanticsNode().boundsInRoot
        assertTrue(detailBounds.bottom <= nextHeaderBounds.top + 1f)
    }
}
