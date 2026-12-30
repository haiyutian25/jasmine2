package com.jasmine.feature.home

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotDisplayed
import androidx.compose.ui.test.assertIsNotSelected
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasScrollToIndexAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToIndex
import com.jasmine.core.designsystem.JasmineTheme
import com.jasmine.domain.model.AppLanguage
import com.jasmine.domain.model.AppTheme
import com.jasmine.domain.model.ChatModelProfile
import com.jasmine.domain.model.ChatProviderConfig
import com.jasmine.domain.model.NavigationStyle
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
                    onDeleteModelProfile = {},
                    onExportCrashLogs = {},
                    onExportAppLogs = {},
                    onRefreshAppLogs = {},
                )
            }
        }
    }

    private fun capture(name: String) {
        if (System.getenv("JASMINE_SETTINGS_PREVIEW") != "1") return
        val bitmap = compose.onRoot().captureToImage().asAndroidBitmap()
        File("build/$name.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }
}
