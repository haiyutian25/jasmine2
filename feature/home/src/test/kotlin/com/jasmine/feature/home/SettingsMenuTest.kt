package com.jasmine.feature.home

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsNotDisplayed
import androidx.compose.ui.test.assertIsNotSelected
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasScrollToIndexAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipe
import androidx.compose.ui.test.swipeUp
import com.jasmine.core.designsystem.JasmineTheme
import com.jasmine.domain.model.AppLanguage
import com.jasmine.domain.model.AppTheme
import com.jasmine.domain.model.ChatCompactionSettings
import com.jasmine.domain.model.ChatContextUsage
import com.jasmine.domain.model.ChatModelProfile
import com.jasmine.domain.model.ChatPinChoice
import com.jasmine.domain.model.ChatProviderConfig
import com.jasmine.domain.model.ChatRole
import com.jasmine.domain.model.NavigationStyle
import com.jasmine.domain.repository.LinuxStatus
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "zh-rCN-w390dp-h844dp-xxhdpi")
class SettingsMenuTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    private val profiles = listOf(
        ChatModelProfile(
            id = "jasmine-large",
            providerName = "Jasmine Lab",
            model = "jasmine-large",
            maxInputTokens = 128_000,
            supportsImages = true,
        ),
        ChatModelProfile(
            id = "atlas-pro",
            providerName = "Atlas",
            model = "atlas-pro",
            protocol = "anthropic",
            maxInputTokens = 200_000,
        ),
        ChatModelProfile(
            id = "nova-flash",
            providerName = "Nova AI",
            model = "nova-flash",
            protocol = "gemini",
            maxInputTokens = 1_000_000,
            supportsImages = true,
            supportsReasoning = false,
        ),
    )

    @Test
    fun localLinuxCommandChecksUtf8BytesBeforeRunning() {
        val status = LinuxStatus("arm64-v8a", installed = true, enabled = false)
        val calls = mutableListOf<String>()
        compose.setContent {
            JasmineTheme(darkTheme = false) {
                LinuxSettingsPage(LinuxState(status), {}, {}, { calls.add(it) }, {}, {})
            }
        }
        compose.onNodeWithText("允许 AI 请求执行命令").assertIsOff()
        val field = compose.onNodeWithText("本机命令")
        val run = compose.onNodeWithText("运行命令")
        val atLimit = "字".repeat(1365) + "a"
        field.performScrollTo().performTextReplacement(atLimit + "b")
        compose.onNodeWithText("命令超过 4096 字节", substring = true).assertExists()
        run.assertIsNotEnabled()
        field.performTextReplacement(atLimit)
        run.performScrollTo().assertIsEnabled().performClick()
        compose.runOnIdle { assertEquals(listOf(atLimit), calls) }
    }

    @Test
    fun linuxApprovalShowsEachPurposeAndWholeCommandAndNeverReusesAnAnswer() {
        val first = "cat /etc/alpine-release\npwd"
        val firstPurpose = "查看 Alpine 版本和当前工作目录。"
        val prompt = mutableStateOf(LinuxPrompt(1, first, firstPurpose))
        val replies = mutableListOf<Boolean>()
        compose.setContent {
            JasmineTheme(darkTheme = false) {
                LinuxCommandSheet(prompt.value) { replies.add(it) }
            }
        }
        compose.onNodeWithText("用途").assertIsDisplayed()
        compose.onNodeWithText("在手机的 Alpine Linux 中执行", substring = true).assertDoesNotExist()
        compose.onNodeWithText("PRoot", substring = true).assertDoesNotExist()
        compose.onNodeWithText(firstPurpose).assertIsDisplayed()
        compose.onNodeWithText(first).assertIsDisplayed()
        capture("linux-purpose", dialog = true)
        val title = compose.onNodeWithText("允许 AI 运行这条命令吗？")
        title.performTouchInput { swipe(center, center + Offset(0f, height * 8f)) }
        title.assertIsDisplayed()
        compose.onNode(isDialog()).performTouchInput { click(topCenter) }
        title.assertIsDisplayed()
        compose.onNodeWithText(first).performTouchInput { swipe(center, center - Offset(0f, height * 3f)) }
        compose.onNodeWithText(first).assertIsDisplayed()
        compose.runOnIdle { assertEquals(emptyList<Boolean>(), replies) }
        click("拒绝")
        compose.runOnIdle { prompt.value = LinuxPrompt(2, "ls -la", "列出目录中的隐藏文件。") }
        compose.onNodeWithText(firstPurpose).assertDoesNotExist()
        compose.onNodeWithText("列出目录中的隐藏文件。").assertIsDisplayed()
        compose.onNodeWithText("ls -la").assertIsDisplayed()
        compose.runOnIdle { assertEquals(listOf(false), replies) }
        click("仅允许这次")
        compose.runOnIdle { assertEquals(listOf(false, true), replies) }
    }

    @Test
    @Config(qualifiers = "en-rUS-w320dp-h480dp-xxhdpi")
    fun linuxCommandSheetScrollsLongCommandsWithoutMovingTheActions() {
        val command = (1..100).joinToString("\n") { "echo $it" }
        val replies = mutableListOf<Boolean>()
        compose.setContent {
            JasmineTheme(darkTheme = true) {
                LinuxCommandSheet(LinuxPrompt(1, command, "Print the numbers.")) { replies.add(it) }
            }
        }
        val purpose = compose.onNodeWithText("Purpose")
        purpose.assertIsDisplayed()
        compose.onNodeWithText("Allow once").assertIsDisplayed()
        compose.onNodeWithText("Deny").assertIsDisplayed()
        compose.onNodeWithText(command).performTouchInput { swipeUp() }
        purpose.assertIsNotDisplayed()
        compose.onNodeWithText("Allow once").assertIsDisplayed()
        compose.onNodeWithText("Deny").assertIsDisplayed()
        compose.runOnIdle { assertEquals(emptyList<Boolean>(), replies) }
        capture("linux-long-command", dialog = true)
    }

    @Test
    fun contextSettingsValidateThresholdsAndSaveOnlyTheActiveProfile() {
        var saved: Pair<String, ChatCompactionSettings>? = null
        showSettings(active = profiles[1], onSaveContext = { id, settings -> saved = id to settings })
        click("上下文管理")
        compose.onNodeWithText("当前模型 · atlas-pro").assertIsDisplayed()
        compose.onNodeWithText("180,000", substring = true).assertIsDisplayed()
        compose.onNodeWithText("回合结束压缩阈值").assertDoesNotExist()
        capture("context-management")
        val save = compose.onNodeWithText("保存")
        val auto = compose.onNodeWithText("自动压缩阈值")
        auto.performTextReplacement("91")
        save.assertIsNotEnabled()
        auto.performTextReplacement("70")
        compose.onNodeWithText("140,000", substring = true).assertIsDisplayed()
        click("回合结束后自动压缩")
        val post = compose.onNodeWithText("回合结束压缩阈值")
        post.performTextReplacement("0")
        save.assertIsNotEnabled()
        post.performTextReplacement("85")
        compose.onNodeWithText("自定义提示词").performScrollTo().performTextReplacement("保留关键决定")
        save.performScrollTo().assertIsEnabled().performClick()
        val expected = ChatCompactionSettings(
            autoCompactThresholdPercent = 70,
            postTurnCompactThresholdPercent = 85,
            compactPrompt = "保留关键决定",
        )
        compose.runOnIdle { assertEquals("atlas-pro" to expected, saved) }
        compose.onNodeWithText("恢复默认提示词").performScrollTo().performClick()
        compose.onNodeWithText("按 Token 数").performScrollTo().performClick()
        auto.performTextReplacement("0")
        save.assertIsNotEnabled()
        auto.performTextReplacement("64000")
        click("回合结束后自动压缩")
        save.performScrollTo().performClick()
        compose.runOnIdle { assertEquals("atlas-pro" to ChatCompactionSettings(autoCompactTokenLimit = 64_000), saved) }
        back()
        compose.onNodeWithText("模型服务").assertIsDisplayed()
    }

    @Test
    @Config(qualifiers = "en-rUS-w320dp-h580dp-xxhdpi")
    fun contextSettingsLoadExistingInstructionsAndRestoreTheDefault() {
        val current = profiles.first().copy(
            compaction = ChatCompactionSettings(compactPrompt = "Existing instructions", autoCompactTokenLimit = 50000),
        )
        var saved: ChatCompactionSettings? = null
        showSettings(dark = true, models = listOf(current), onSaveContext = { _, settings -> saved = settings })
        compose.onNodeWithText("Context management").performScrollTo().performClick()
        compose.onNodeWithText("50000").assertIsDisplayed()
        capture("context-management-dark")
        compose.onNodeWithText("Existing instructions").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Restore default instructions").performScrollTo().performClick()
        compose.onNodeWithText("Save").performScrollTo().performClick()
        compose.runOnIdle { assertEquals(ChatCompactionSettings(autoCompactTokenLimit = 50000), saved) }
    }

    @Test
    fun manualPinDialogRequiresExplicitSelectionAndConfirmation() {
        val prompt = PinPrompt(
            1, true, listOf(
                ChatPinChoice(7, ChatRole.USER, "保留现有压缩卡片", false),
                ChatPinChoice(8, ChatRole.ASSISTANT, "已确认范围", false),
            ),
        )
        val replies = mutableListOf<List<Long>?>()
        compose.setContent { JasmineTheme(darkTheme = false) { PinBeforeCompactionDialog(prompt) { replies.add(it) } } }
        compose.onNodeWithText("手动压缩").assertIsDisplayed()
        compose.onNodeWithText("固定并压缩").assertIsNotEnabled()
        compose.onNodeWithText("保留现有压缩卡片").assertIsOff().performClick().assertIsOn()
        capture("pin-manual", dialog = true)
        compose.onNodeWithText("已确认范围").assertIsOff().performClick()
        compose.runOnIdle { assertEquals(0, replies.size) }
        click("固定并压缩")
        compose.runOnIdle { assertEquals(listOf(listOf(7L, 8L)), replies) }
    }

    @Test
    @Config(qualifiers = "zh-rCN-w320dp-h580dp-xxhdpi")
    fun autoPinDialogSkipsWithoutApplyingDraftAndAllowsExplicitUnpin() {
        val prompt = PinPrompt(
            2, false, listOf(
                ChatPinChoice(5, ChatRole.USER, "请记住这条约束", true),
                ChatPinChoice(6, ChatRole.ASSISTANT, "新回答", false),
            ),
        )
        val replies = mutableListOf<List<Long>?>()
        compose.setContent { JasmineTheme(darkTheme = true) { PinBeforeCompactionDialog(prompt) { replies.add(it) } } }
        compose.onNodeWithText("自动压缩").assertIsDisplayed()
        capture("pin-auto-dark", dialog = true)
        compose.onNodeWithText("新回答").assertIsOff().performClick()
        compose.onNodeWithText("请记住这条约束").performScrollTo().assertIsOn()
        click("跳过，继续压缩")
        compose.runOnIdle { assertEquals(listOf(null), replies) }
        compose.onNodeWithText("新回答").performScrollTo().performClick()
        compose.onNodeWithText("请记住这条约束").performScrollTo().performClick()
        click("取消固定并压缩")
        compose.runOnIdle { assertEquals(emptyList<Long>(), replies.last()) }
    }

    @Test
    fun expandingPinDialogTextDoesNotSelectOrSubmitTheMessage() {
        val text = "第一行\n第二行\n第三行\n第四行\n第五行"
        val prompt = PinPrompt(3, false, listOf(ChatPinChoice(9, ChatRole.USER, text, false)))
        val replies = mutableListOf<List<Long>?>()
        compose.setContent { JasmineTheme(darkTheme = false) { PinBeforeCompactionDialog(prompt) { replies.add(it) } } }
        click("查看全文")
        compose.onNodeWithText(text).assertIsOff()
        click("收起")
        compose.onNodeWithText(text).assertIsOff()
        compose.onNodeWithText("固定并压缩").assertIsNotEnabled()
        compose.runOnIdle { assertEquals(0, replies.size) }
        click("跳过，继续压缩")
        compose.runOnIdle { assertEquals(listOf(null), replies) }
    }

    @Test
    fun contextSheetOpensSettingsAndCompactsWithoutSendingDraft() {
        val active = profiles.first().copy(
            baseUrl = "https://example.invalid",
            apiKey = "fixture",
            compaction = ChatCompactionSettings(autoCompactThresholdPercent = 70),
        )
        val state = mutableStateOf(
            HomeUiState(
                modelProfiles = listOf(active),
                config = active.toProviderConfig(),
                input = "草稿内容",
                attachments = listOf("附件"),
            ),
        )
        val actions = mutableListOf<String>()
        compose.setContent {
            JasmineTheme(darkTheme = false) {
                HomeScreenContent(
                    state = state.value,
                    onInputChange = {},
                    onSend = { error("不应触发输入框发送") },
                    onNewConversation = {},
                    onSendPrompt = { actions.add(it) },
                    onChatUiStateChanged = { _, _ -> },
                    onCancel = {},
                    onAddAttachment = {},
                    onRemoveAttachment = {},
                    onSaveConfig = {},
                    onSaveCompaction = { _, _ -> },
                    onOpenSettings = { state.value = state.value.copy(isSettingsOpen = true) },
                    onDismissSettings = { state.value = state.value.copy(isSettingsOpen = false) },
                    onSelectNavigationStyle = {},
                    onSelectAppTheme = {},
                    onSelectAppLanguage = {},
                    onCheckForUpdate = {},
                    onDownloadUpdate = {},
                    onCancelUpdateDownload = {},
                    onInstallUpdate = {},
                    onDismissError = {},
                    onRecoverBlockedActions = {},
                )
            }
        }
        click("0%")
        compose.onNodeWithText("立即压缩").performScrollTo().assertIsNotEnabled()
        compose.onNodeWithText("上下文管理").performScrollTo().performClick()
        compose.onNodeWithText("自动压缩阈值").assertIsDisplayed()
        back()
        compose.onNodeWithText("上下文管理").assertDoesNotExist()
        compose.runOnIdle {
            state.value = state.value.copy(
                contextUsage = ChatContextUsage("chat", 32_000, 128_000),
                messages = listOf(ChatMessageUi(1, ChatRole.USER, "已有对话")),
                isSending = true,
            )
        }
        click("25%")
        compose.onNodeWithText("89,600", substring = true).performScrollTo().assertIsDisplayed()
        val compact = compose.onNodeWithText("立即压缩")
        compact.performScrollTo().assertIsNotEnabled()
        compose.runOnIdle { state.value = state.value.copy(isSending = false) }
        compact.assertIsEnabled().performClick()
        compact.assertDoesNotExist()
        compose.runOnIdle { assertEquals(listOf("/compact"), actions) }
        compose.onNodeWithText("草稿内容").assertIsDisplayed()
    }

    @Test
    @Config(qualifiers = "en-rUS-w320dp-h580dp-xxhdpi")
    fun contextSheetShowsFixedThresholdWhenWindowIsUnknown() {
        compose.setContent {
            JasmineTheme(darkTheme = true) {
                ChatContextSheetContent(
                    usage = null,
                    fallbackSize = null,
                    settings = ChatCompactionSettings(autoCompactTokenLimit = 1, postTurnCompactThresholdPercent = 80),
                    canCompact = false,
                    onCompact = {},
                    onManage = {},
                )
            }
        }
        compose.onNodeWithText("Context size not set").assertIsDisplayed()
        compose.onNodeWithText("System prompt").assertIsDisplayed()
        compose.onNodeWithText("reaches 1 token.", substring = true).performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Compress now").performScrollTo().assertIsNotEnabled()
        compose.onNodeWithText("Context management").performScrollTo().assertIsDisplayed()
        capture("context-usage-dark")
    }

    @Test
    fun contextSettingsOfferModelSetupWhenNoProfileExists() {
        showSettings(models = emptyList())
        click("上下文管理")
        compose.onNodeWithText("保存").assertDoesNotExist()
        click("模型服务")
        compose.onNodeWithText("添加服务商").assertIsDisplayed()
    }

    @Test
    fun activeModelOpensEditorAndBackRestoresTheServiceList() {
        showSettings()
        compose.onNodeWithText("设置").assertIsDisplayed()
        compose.onNodeWithText("当前模型 · jasmine-large").assertIsDisplayed()
        capture("settings-menu")
        click("模型服务")
        compose.onNodeWithText("使用中").assertIsDisplayed()
        compose.onNodeWithText("Jasmine Lab", substring = true).assertIsDisplayed()
        capture("settings-models")
        compose.onNode(hasText("jasmine-large", substring = true) and hasClickAction()).performClick()
        compose.onNodeWithText("编辑服务商").assertIsDisplayed()
        compose.onNodeWithText("Jasmine Lab").assertIsDisplayed()
        back()
        compose.onNodeWithText("使用中").assertIsDisplayed()
        openAddForm()
    }

    @Test
    @Config(qualifiers = "en-rUS-w320dp-h680dp-xxhdpi")
    fun narrowEnglishListShowsTheActiveModelsProtocolAndLimit() {
        val name = "jasmine-reasoning-large-2026-12-extended-context-preview"
        val active = profiles.first().copy(id = name, model = name, api = "responses")
        showSettings(models = listOf(profiles[1], active, profiles[2]), active = active)
        capture("settings-menu-narrow")
        click("Model services")
        compose.onNode(hasText("Add provider") and hasClickAction()).assertIsDisplayed()
        compose.onNodeWithText("In use").assertIsDisplayed()
        compose.onNode(
            hasText(name) and hasText("In use") and hasText("OpenAI Responses") and hasText("Max input 128K"),
        ).assertIsDisplayed()
        capture("settings-models-narrow")
    }

    @Test
    @Config(qualifiers = "zh-rCN-w840dp-h720dp-xhdpi")
    fun wideMenuOpensLongListAndKeepsPositionAfterEditing() {
        val models = List(15) { index ->
            profiles.first().copy(id = "model-$index", model = "model-$index")
        }
        showSettings(models = models)
        compose.onNodeWithText("浅色").assertIsSelected()
        capture("settings-menu-wide")
        click("模型服务")
        compose.onNode(hasScrollToIndexAction()).performScrollToIndex(12)
        click("model-12")
        compose.onNodeWithText("编辑服务商").assertIsDisplayed()
        back()
        compose.onNodeWithText("model-12").assertIsDisplayed()
        compose.onNodeWithText("添加服务商").assertIsDisplayed()
    }

    @Test
    fun themePreviewChangesTheSelectionAndOpensDarkModelServices() {
        showSettings()
        compose.onNodeWithText("浅色").assertIsSelected()
        compose.onNodeWithText("深色").assertIsNotSelected().performClick()
        compose.onNodeWithText("浅色").assertIsNotSelected()
        compose.onNodeWithText("深色").assertIsSelected()
        click("模型服务")
        compose.onNodeWithText("使用中").assertIsDisplayed()
        capture("settings-models-dark")
    }

    @Test
    @Config(qualifiers = "zh-rCN-w360dp-h480dp-xxhdpi")
    fun backFromDiagnosticsKeepsTheMenuScrollPosition() {
        showSettings()
        val logs = compose.onNode(hasText("运行日志") and hasClickAction())
        logs.assertIsNotDisplayed().performScrollTo().assertIsDisplayed().performClick()
        compose.onNodeWithText("一键导出到下载目录").assertIsDisplayed()
        back()
        logs.assertIsDisplayed()
    }

    @Test
    fun darkEmptyListOffersTheAddForm() {
        showSettings(dark = true, models = emptyList())
        click("模型服务")
        compose.onNodeWithText("使用中").assertDoesNotExist()
        capture("settings-empty")
        openAddForm()
    }

    @Test
    fun languageAndNavigationOptionsStillDispatchTheirSelections() {
        var language: AppLanguage? = null
        var navigation: NavigationStyle? = null
        showSettings(dark = true, onLanguage = { language = it }, onNavigation = { navigation = it })
        capture("settings-menu-dark")
        click(compose.activity.getString(R.string.settings_language))
        click(compose.activity.getString(R.string.settings_language_english))
        compose.runOnIdle { assertEquals(AppLanguage.ENGLISH, language) }
        back()
        click(compose.activity.getString(R.string.settings_navigation_style))
        click(compose.activity.getString(R.string.settings_nav_liquid))
        compose.runOnIdle { assertEquals(NavigationStyle.LIQUID, navigation) }
    }

    private fun openAddForm() {
        click("添加服务商")
        compose.onNodeWithText("添加服务商").assertIsDisplayed()
        compose.onNodeWithText("Base URL").assertIsDisplayed()
    }

    private fun click(label: String) {
        compose.onNode(hasText(label) and hasClickAction()).performClick()
    }

    private fun back() {
        compose.runOnIdle { compose.activity.onBackPressedDispatcher.onBackPressed() }
    }

    private fun showSettings(
        dark: Boolean = false,
        models: List<ChatModelProfile> = profiles,
        active: ChatModelProfile? = models.firstOrNull(),
        onLanguage: (AppLanguage) -> Unit = {},
        onNavigation: (NavigationStyle) -> Unit = {},
        onSaveContext: (String, ChatCompactionSettings) -> Unit = { _, _ -> },
    ) {
        val theme = mutableStateOf(if (dark) AppTheme.DARK else AppTheme.LIGHT)
        val state = HomeUiState(
            modelProfiles = models,
            config = active?.toProviderConfig() ?: ChatProviderConfig(),
            currentVersion = "1.0.0",
        )
        compose.setContent {
            JasmineTheme(darkTheme = theme.value == AppTheme.DARK) {
                SettingsRoute(
                    state = state.copy(appTheme = theme.value),
                    onBack = {},
                    onSelectNavigationStyle = onNavigation,
                    onSelectAppTheme = { theme.value = it },
                    onSelectAppLanguage = onLanguage,
                    onCheckForUpdate = {},
                    onDownloadUpdate = {},
                    onCancelUpdateDownload = {},
                    onInstallUpdate = {},
                    onSaveModelProfile = { _, _ -> },
                    onSaveCompaction = onSaveContext,
                    onDeleteModelProfile = {},
                    onExportCrashLogs = {},
                    onExportAppLogs = {},
                    onRefreshAppLogs = {},
                )
            }
        }
    }

    private fun capture(name: String, dialog: Boolean = false) {
        if (System.getenv("JASMINE_SETTINGS_PREVIEW") != "1") return
        val node = if (dialog) compose.onNode(isDialog()) else compose.onRoot()
        val bitmap = node.captureToImage().asAndroidBitmap()
        File("build/$name.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }
}
