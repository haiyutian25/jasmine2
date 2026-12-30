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
import com.jasmine.domain.model.ChatCompaction
import com.jasmine.domain.model.ChatCompactionPhase
import com.jasmine.domain.model.ChatCompactionReason
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "zh-rCN-w390dp-h780dp-xxhdpi")
class ChatCompactionCardTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    private val progress = ChatCompaction(
        id = 1,
        phase = ChatCompactionPhase.PROGRESS,
        reason = ChatCompactionReason.BUDGET,
        beforeTokens = 118_000,
        beforeMessages = 86,
        contextSize = 128_000,
        summaryChars = 256,
    )

    @Test
    fun progressBecomesExpandableSummaryWithDuration() {
        val event = mutableStateOf(progress)
        val duration = mutableStateOf<Long?>(2400L)
        compose.setContent {
            JasmineTheme {
                Column(Modifier.padding(12.dp)) {
                    ChatCompactionEventRow(
                        ChatCompactionUi(event.value, toolsBefore = 0, durationMs = duration.value),
                    )
                }
            }
        }
        compose.onNodeWithText("正在压缩上下文…").assertIsDisplayed()
        compose.onNodeWithText("对话摘要").assertDoesNotExist()
        compose.runOnIdle {
            event.value = progress.copy(
                phase = ChatCompactionPhase.COMPLETED,
                afterTokens = 24_000,
                afterMessages = 18,
                summaryChars = 512,
            )
        }
        compose.onNodeWithText("已压缩上下文").assertIsDisplayed()
        compose.onNodeWithText("86 条消息").assertIsDisplayed()
        compose.onNodeWithText("2.4s").assertIsDisplayed()
        compose.onNodeWithText("对话摘要").assertDoesNotExist()
        compose.onNodeWithText("已压缩上下文").performClick()
        compose.onNodeWithText("对话摘要").assertIsDisplayed()
        compose.onNodeWithText("触发原因：达到自动压缩阈值").assertIsDisplayed()
        compose.onNodeWithText("上下文消息：86 → 18 条").assertIsDisplayed()
        compose.onNodeWithText("摘要长度：512 字").assertIsDisplayed()
        compose.onNodeWithText("已压缩上下文").performClick()
        compose.onNodeWithText("对话摘要").assertDoesNotExist()
    }

    @Test
    fun retryAndFailureKeepHistory() {
        val event = mutableStateOf(
            progress.copy(
                phase = ChatCompactionPhase.RETRYING,
                reason = ChatCompactionReason.CONTEXT_LIMIT,
                retries = 1,
                contextSize = null,
                summaryChars = 0,
            ),
        )
        compose.setContent {
            JasmineTheme(darkTheme = true) {
                Column(Modifier.padding(12.dp)) {
                    ChatCompactionEventRow(ChatCompactionUi(event.value, toolsBefore = 1, durationMs = 900))
                }
            }
        }
        compose.onNodeWithText("正在重试压缩…").assertIsDisplayed()
        compose.runOnIdle { event.value = event.value.copy(phase = ChatCompactionPhase.FAILED) }
        compose.onNodeWithText("上下文压缩失败").assertIsDisplayed()
        compose.onNodeWithText("0.9s").assertIsDisplayed()
        compose.onNodeWithText("上下文压缩失败").performClick()
        compose.onNodeWithText("原有聊天记录已保留").assertIsDisplayed()
        compose.onNodeWithText("触发原因：模型报告输入超限").assertIsDisplayed()
    }

    @Test
    fun startedAndCancelledDoNotInventSavings() {
        val event = mutableStateOf(
            progress.copy(phase = ChatCompactionPhase.CANCELLED, afterTokens = null, summaryChars = 0),
        )
        compose.setContent {
            JasmineTheme { ChatCompactionEventRow(ChatCompactionUi(event.value, toolsBefore = 0)) }
        }
        compose.onNodeWithText("已停止压缩上下文").assertIsDisplayed()
        compose.onNodeWithText("已停止压缩上下文").performClick()
        compose.onNodeWithText("原有聊天记录已保留").assertIsDisplayed()
    }
}
