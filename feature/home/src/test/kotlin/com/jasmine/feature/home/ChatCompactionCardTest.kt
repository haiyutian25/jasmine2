package com.jasmine.feature.home

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasProgressBarRangeInfo
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import com.jasmine.core.designsystem.JasmineTheme
import com.jasmine.domain.model.ChatCompaction
import com.jasmine.domain.model.ChatCompactionPhase
import com.jasmine.domain.model.ChatCompactionReason
import org.junit.Assert.assertEquals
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
    fun progressBecomesComparisonWithExpandableDetails() {
        val event = mutableStateOf(progress)
        var expansions = 0
        compose.setContent {
            JasmineTheme {
                Column(Modifier.padding(12.dp)) {
                    ChatCompactionCard(ChatCompactionUi(event.value, toolsBefore = 0)) { expansions++ }
                }
            }
        }
        compose.onNodeWithText("正在压缩上下文").assertIsDisplayed()
        compose.onNodeWithText("正在生成摘要 · 256 字").assertIsDisplayed()
        compose.onNodeWithText("压缩后").assertDoesNotExist()
        val activity = hasProgressBarRangeInfo(ProgressBarRangeInfo.Indeterminate)
        compose.onNode(activity, useUnmergedTree = true).assertIsDisplayed()
        compose.runOnIdle {
            event.value = progress.copy(
                phase = ChatCompactionPhase.COMPLETED,
                afterTokens = 24_000,
                afterMessages = 18,
                summaryChars = 512,
            )
        }
        compose.onNodeWithText("预计释放 94K tokens").assertIsDisplayed()
        compose.onNode(activity, useUnmergedTree = true).assertDoesNotExist()
        compose.onNodeWithText("118K tokens · 92%").assertIsDisplayed()
        compose.onNodeWithText("24K tokens · 19%").assertIsDisplayed()
        compose.onNodeWithText("触发原因").assertDoesNotExist()
        compose.onNodeWithText("上下文已压缩").performClick()
        compose.onNodeWithText("达到自动压缩阈值").assertIsDisplayed()
        compose.onNodeWithText("86 → 18 条").assertIsDisplayed()
        compose.onNodeWithText("512 字").assertIsDisplayed()
        compose.onNodeWithText("上下文已压缩").performClick()
        compose.onNodeWithText("触发原因").assertDoesNotExist()
        compose.runOnIdle { assertEquals(1, expansions) }
    }

    @Test
    fun retryAndFailureDoNotClaimSavingsOrInventAWindow() {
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
                    ChatCompactionCard(ChatCompactionUi(event.value, toolsBefore = 1))
                }
            }
        }
        compose.onNodeWithText("正在重试压缩").assertIsDisplayed()
        compose.onNodeWithText("118K tokens").assertIsDisplayed()
        compose.runOnIdle { event.value = event.value.copy(phase = ChatCompactionPhase.FAILED) }
        compose.onNodeWithText("上下文压缩失败").assertIsDisplayed()
        compose.onNodeWithText("压缩后").assertDoesNotExist()
        compose.onNodeWithText("原有聊天记录已保留").assertIsDisplayed()
    }

    @Test
    fun noSavingsAreInventedWhenTheSummaryIsLargeOrTheEstimateIsMissing() {
        val event = mutableStateOf(
            progress.copy(phase = ChatCompactionPhase.COMPLETED, beforeTokens = 960, afterTokens = 1000),
        )
        compose.setContent {
            JasmineTheme { ChatCompactionCard(ChatCompactionUi(event.value, toolsBefore = 0)) }
        }
        compose.onNodeWithText("预计增加 40 tokens").assertIsDisplayed()
        compose.runOnIdle { event.value = event.value.copy(afterTokens = 960) }
        compose.onNodeWithText("预计用量不变").assertIsDisplayed()
        compose.runOnIdle { event.value = event.value.copy(afterTokens = null) }
        compose.onNodeWithText("摘要已生成").assertIsDisplayed()
        compose.onNodeWithText("压缩后").assertDoesNotExist()
    }

    @Test
    @Config(qualifiers = "en-rUS-w320dp-h680dp-xxhdpi")
    fun expandedEnglishCardKeepsDetailsOnCancellation() {
        val event = mutableStateOf(
            progress.copy(phase = ChatCompactionPhase.STARTED, beforeMessages = 1, summaryChars = 0),
        )
        compose.setContent {
            JasmineTheme { ChatCompactionCard(ChatCompactionUi(event.value, toolsBefore = 0)) }
        }
        compose.onNodeWithText("Organizing 1 message").assertIsDisplayed()
        compose.onNodeWithText("Compacting context").performClick()
        compose.onNodeWithText("Context window").assertIsDisplayed()
        compose.runOnIdle { event.value = event.value.copy(phase = ChatCompactionPhase.CANCELLED) }
        compose.onNodeWithText("Compaction stopped").assertIsDisplayed()
        compose.onNodeWithText("Chat history preserved").assertIsDisplayed()
        compose.onNodeWithText("Context window").assertIsDisplayed()
        compose.onNodeWithText("After").assertDoesNotExist()
    }
}
