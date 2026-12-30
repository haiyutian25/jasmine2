package com.jasmine.feature.home

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import com.jasmine.core.designsystem.JasmineTheme
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "zh-rCN-w390dp-h780dp-xxhdpi")
class SimulatedPreviewTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    @Test
    fun previewPlaysAllTimelineEventsAndReplays() {
        compose.mainClock.autoAdvance = false
        compose.setContent { JasmineTheme { SimulatedPreviewPage() } }
        compose.mainClock.advanceTimeBy(100)
        compose.onNodeWithText("聊天时间线预览").assertIsDisplayed()
        compose.onNodeWithText("正在压缩上下文…").assertIsDisplayed()
        compose.mainClock.advanceTimeBy(6_000)
        compose.onNodeWithText("已压缩上下文").assertExists()
        compose.onNodeWithText("已思考 6 秒").assertExists()
        compose.onNodeWithText("运行命令").assertExists()
        compose.onNodeWithText("运行 Python 脚本").assertExists()
        compose.onNodeWithText("写入文件").assertExists()
        compose.onNodeWithText("修改 growth.py").assertExists()
        compose.onNodeWithText("生成分析简报").assertExists()
        compose.onNodeWithText("Supabase").assertExists()
        compose.onNodeWithText("搜索了 3 个来源").assertExists()
        compose.onNodeWithText("重播").performClick()
        compose.mainClock.advanceTimeBy(100)
        compose.onNodeWithText("正在压缩上下文…").assertIsDisplayed()
        compose.onNodeWithText("搜索了 3 个来源").assertDoesNotExist()
    }
}
