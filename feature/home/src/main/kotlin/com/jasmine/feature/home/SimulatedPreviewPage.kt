package com.jasmine.feature.home

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.hrm.markdown.parser.MarkdownParserConfig
import com.hrm.markdown.renderer.Markdown
import com.hrm.markdown.renderer.MarkdownDefaults
import com.jasmine.domain.model.ChatCompaction
import com.jasmine.domain.model.ChatCompactionPhase
import com.jasmine.domain.model.ChatCompactionReason
import com.jasmine.domain.model.ChatRole
import kotlinx.coroutines.delay

private const val PreviewTotalSteps = 9

/**
 * 模拟预览：直接使用聊天流的时间线组件，按顺序演示压缩、思考、终端、Python、
 * 写入文件、diff、Skills、MCP 与联网搜索的进行中状态和展开详情。
 */
@Composable
internal fun SimulatedPreviewPage() {
    var replay by remember { mutableIntStateOf(0) }
    var step by remember { mutableIntStateOf(0) }
    val mutedColor = MaterialTheme.colorScheme.onSurfaceVariant

    LaunchedEffect(replay) {
        step = 0
        for (index in 1..PreviewTotalSteps) {
            delay(420)
            step = index
        }
    }

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
        SettingsHeader(title = stringResource(R.string.settings_preview))
        Column(
            modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = "聊天时间线预览",
                    style = MaterialTheme.typography.titleMedium,
                    color = MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier.weight(1f),
                )
                TextButton(onClick = {
                    step = 0
                    replay++
                }) { Text("重播") }
            }
            Text(
                text = "点击事件行可展开或收起详情，进行中的事件会在完成后显示耗时与状态。",
                color = mutedColor,
                fontSize = 12.sp,
            )
            key(replay) {
                PreviewConversation(step)
            }
        }
    }
}

@Composable
private fun PreviewConversation(step: Int) {
    val message = remember(step) { previewMessage(step) }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        ChatUserBubble(
            content = "帮我分析近 7 天的用户增长情况，和上周对比，生成一份简报。",
            modifier = Modifier.padding(bottom = 6.dp),
        )
        ChatAssistantTimeline(
            message = message,
            onCopyResult = {},
            modifier = Modifier.fillMaxWidth().padding(bottom = 3.dp),
        )
        if (step >= PreviewTotalSteps) {
            Markdown(
                markdown = markdownForDisplay(previewAnswer),
                modifier = Modifier.fillMaxWidth(),
                colors = MarkdownDefaults.material3Colors(),
                enableScroll = false,
                parserConfig = MarkdownParserConfig.LlmStreaming,
            )
        }
    }
}

private fun previewMessage(step: Int): ChatMessageUi {
    val compactDone = step >= 1
    val compact = ChatCompaction(
        id = 1,
        phase = if (compactDone) ChatCompactionPhase.COMPLETED else ChatCompactionPhase.PROGRESS,
        reason = ChatCompactionReason.BUDGET,
        beforeTokens = 118_000,
        afterTokens = if (compactDone) 24_000 else null,
        contextSize = 128_000,
        beforeMessages = 6,
        afterMessages = if (compactDone) 3 else null,
        summaryChars = if (compactDone) 512 else 0,
        summary = if (compactDone) previewCompactionSummary else null,
    )
    val tools = buildList {
        if (step >= 2) {
            add(
                previewTool(
                    callId = "preview-shell",
                    name = "run_command",
                    arguments = """{"command":"python example.py","purpose":"运行示例脚本，核对计算结果。"}""",
                    output = "0.2",
                    running = step == 2,
                    durationMs = 700,
                ),
            )
        }
        if (step >= 3) {
            add(
                previewTool(
                    callId = "preview-python",
                    name = "python_execute",
                    arguments = """{"code":"days = [890, 1380, 1240]\ntotal = sum(days)\nprint(total, round(total / len(days)))"}""",
                    output = "3510 1170",
                    running = step == 3,
                    durationMs = 1200,
                ),
            )
        }
        if (step >= 4) {
            add(
                previewTool(
                    callId = "preview-write",
                    name = "write_file",
                    arguments = """{"path":"usage.md","content":"# growth 用法\n\n`growth(now, prev)` 返回相对增长率。\n\n例如，`growth(120, 100)` 返回 `0.2`，即增长 20%。"}""",
                    running = step == 4,
                    durationMs = 300,
                ),
            )
        }
        if (step >= 5) {
            add(
                previewTool(
                    callId = "preview-edit",
                    name = "edit_file",
                    arguments = """{"file_path":"growth.py","old_string":"return (now - prev) / prev","new_string":"if prev == 0:\n    return None\nreturn (now - prev) / prev * 100"}""",
                    running = step == 5,
                    durationMs = 600,
                ),
            )
        }
        if (step >= 6) {
            add(
                previewTool(
                    callId = "preview-skill",
                    name = "load_skill",
                    arguments = """{"skill":"growth-report","description":"已套用增长简报模板，提取关键指标、绘制趋势图并排版成 1 页 PDF。"}""",
                    running = step == 6,
                    durationMs = 2400,
                ),
            )
        }
        if (step >= 7) {
            add(
                previewTool(
                    callId = "preview-mcp",
                    name = "mcp__supabase__execute_sql",
                    arguments = """{"query":"SELECT day, new_users, prev, change FROM daily_users ORDER BY day DESC LIMIT 4"}""",
                    output = previewMcpOutput,
                    running = step == 7,
                    durationMs = 800,
                ),
            )
        }
        if (step >= 8) {
            add(
                previewTool(
                    callId = "preview-web",
                    name = "web_search",
                    arguments = """{"query":"MCP vs Skills"}""",
                    output = previewWebOutput,
                    running = step == 8,
                    durationMs = 1300,
                ),
            )
        }
    }
    val thought = "用户想了解近期用户增长，需要和上周对比并整理成简报。\n" +
        "先确定口径：指标是新增用户，两个周期的天数必须一致。\n" +
        "分别汇总两个周期总量，用（本期 − 上期）÷ 上期计算增长率，再找出新增最多的一天并生成趋势图。"
    return ChatMessageUi(
        id = 1,
        role = ChatRole.ASSISTANT,
        content = if (step >= PreviewTotalSteps) previewAnswer else "",
        reasoning = if (step >= 1) thought else "",
        reasoningSeconds = if (step >= 2) 6 else null,
        toolCards = tools,
        compactions = listOf(
            ChatCompactionUi(
                snapshot = compact,
                toolsBefore = 0,
                durationMs = if (compactDone) 2600 else null,
            ),
        ),
        isStreaming = step < PreviewTotalSteps,
    )
}

private fun previewTool(
    callId: String,
    name: String,
    arguments: String,
    output: String? = null,
    running: Boolean,
    durationMs: Long,
): ChatToolCardUi = ChatToolCardUi(
    callId = callId,
    name = name,
    arguments = arguments,
    status = if (running) ToolStatus.RUNNING else ToolStatus.SUCCEEDED,
    output = if (running) null else output,
    durationMs = if (running) null else durationMs,
)

private val previewMcpOutput = """
    {
      "rows": [
        {"day": "2025-06-19", "new_users": 2214, "prev": 1734, "change": 480},
        {"day": "2025-06-18", "new_users": 1718, "prev": 1955, "change": -237},
        {"day": "2025-06-17", "new_users": 1432, "prev": 1420, "change": 12},
        {"day": "2025-06-16", "new_users": 1380, "prev": 890, "change": 490}
      ]
    }
""".trim()

private val previewWebOutput = """
    {
      "results": [
        {
          "title": "Model Context Protocol",
          "url": "https://modelcontextprotocol.io/docs/learn/architecture",
          "description": "MCP 定义了客户端与服务器间的通信协议。"
        },
        {
          "title": "Agent Skills",
          "url": "https://agentskills.io/what-are-skills",
          "description": "每个 Skill 都是包含 SKILL.md 的目录，也可以附带脚本和模板。"
        },
        {
          "title": "AI SDK",
          "url": "https://ai-sdk.dev/docs/ai-sdk-ui/chatbot-tool-usage",
          "description": "聊天工具的输入和输出可以作为消息的一部分展示在对话中。"
        }
      ]
    }
""".trim()

private const val previewCompactionSummary = "近 7 天新增用户较上周增长 18.6%，6 月 19 日单日新增 2,214 人为峰值。\n" +
    "已整理用户增长简报，并生成趋势图供继续查看。"

private const val previewAnswer = "近 7 天新增用户 **12,345** 人，较上周增长 **18.6%**。" +
    "6 月 19 日新增最多，达到 **2,214** 人。完整简报和趋势图已生成，可在对话中继续查看。"
