package com.jasmine.feature.home

import android.content.Intent
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.core.content.FileProvider
import androidx.core.net.toUri
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.jasmine.core.designsystem.floating.nav.FloatingNav
import com.jasmine.core.designsystem.floating.nav.FloatingNavAction
import com.jasmine.core.designsystem.floating.nav.FloatingNavBarStyle
import com.jasmine.core.designsystem.floating.nav.FloatingNavState
import com.jasmine.core.designsystem.floating.nav.FloatingNavStyle
import com.jasmine.core.designsystem.floating.nav.NavIcons
import com.jasmine.core.ui.HandlePendingEffects
import com.jasmine.core.ui.asString
import com.jasmine.domain.model.NavigationStyle
import java.io.File

@Composable
internal fun HomeScreen(
    viewModel: HomeViewModel = hiltViewModel(),
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val snackbarHostState = remember { SnackbarHostState() }
    val context = LocalContext.current

    // 系统返回：设置页先退回聊天页，避免直接退出应用
    BackHandler(enabled = state.isSettingsOpen) {
        viewModel.onEvent(HomeUiEvent.DismissSettings)
    }

    // 待安装的 APK：拿到路径就交给系统安装器，然后清空，避免重组时重复拉起
    val pendingInstall by viewModel.pendingInstall.collectAsStateWithLifecycle()
    LaunchedEffect(pendingInstall) {
        val path = pendingInstall ?: return@LaunchedEffect
        installApk(context = context, path = path)
        viewModel.onInstallHandled()
    }

    HandlePendingEffects(
        effects = state.pendingEffects,
        onConsumed = { id -> viewModel.onEvent(HomeUiEvent.EffectConsumed(id)) },
        onHandleFailure = { id, failure -> viewModel.onEvent(HomeUiEvent.EffectHandleFailed(id, failure)) },
    ) { effect ->
        when (effect) {
            is HomeUiEffect.ShowMessage -> snackbarHostState.showSnackbar(effect.text.asString(context))
        }
    }

    var navState by remember { mutableStateOf(FloatingNavState()) }

    Box(Modifier.fillMaxSize()) {
        HomeScreenContent(
            state = state,
            onInputChange = { viewModel.onEvent(HomeUiEvent.ChatInputChanged(it)) },
            onSend = { viewModel.onEvent(HomeUiEvent.SendMessage) },
            onNewConversation = { viewModel.onEvent(HomeUiEvent.NewConversation) },
            onSendPrompt = { text -> viewModel.onEvent(HomeUiEvent.SendPrompt(text)) },
            onChatUiStateChanged = { id, state ->
                viewModel.onEvent(HomeUiEvent.ChatUiStateChanged(id, state))
            },
            onCancel = { viewModel.onEvent(HomeUiEvent.CancelGeneration) },
            onAddAttachment = { name -> viewModel.onEvent(HomeUiEvent.AddAttachment(name)) },
            onRemoveAttachment = { index -> viewModel.onEvent(HomeUiEvent.RemoveAttachment(index)) },
            onSaveConfig = { viewModel.onEvent(HomeUiEvent.SaveConfig(it)) },
            onOpenSettings = { viewModel.onEvent(HomeUiEvent.OpenSettings) },
            onDismissSettings = { viewModel.onEvent(HomeUiEvent.DismissSettings) },
            onSelectNavigationStyle = { style -> viewModel.onEvent(HomeUiEvent.SetNavigationStyle(style)) },
            onSelectAppTheme = { theme -> viewModel.onEvent(HomeUiEvent.SetAppTheme(theme)) },
            onSelectAppLanguage = { language ->
                viewModel.onEvent(HomeUiEvent.SetAppLanguage(language))
            },
            onCheckForUpdate = { viewModel.onEvent(HomeUiEvent.CheckForUpdate) },
            onDownloadUpdate = { viewModel.onEvent(HomeUiEvent.DownloadUpdate) },
            onCancelUpdateDownload = { viewModel.onEvent(HomeUiEvent.CancelUpdateDownload) },
            onInstallUpdate = { path -> viewModel.onEvent(HomeUiEvent.InstallUpdate(path)) },
            onDismissError = { viewModel.onEvent(HomeUiEvent.DismissError) },
            onRecoverBlockedActions = { viewModel.onEvent(HomeUiEvent.RecoverBlockedActions) },
        )

        FloatingNav(
            tabs = NavTab.entries,
            selectedIndex = if (state.isSettingsOpen) NavTab.SETTINGS.ordinal else NavTab.CHAT.ordinal,
            label = { tab -> stringResource(tab.titleRes) },
            icon = { tab -> if (tab == NavTab.CHAT) NavIcons.Home else NavIcons.Orders },
            state = navState,
            style = FloatingNavStyle(
                barStyle = if (state.navigationStyle == NavigationStyle.SPRING) {
                    FloatingNavBarStyle.SPRING
                } else {
                    FloatingNavBarStyle.LIQUID
                },
            ),
            onSelect = { index ->
                viewModel.onEvent(
                    if (index == NavTab.SETTINGS.ordinal) {
                        HomeUiEvent.OpenSettings
                    } else {
                        HomeUiEvent.DismissSettings
                    },
                )
                navState = navState.fold()
            },
            onAction = { action ->
                navState = when (action) {
                    is FloatingNavAction.Dragged -> navState.dragged(action.dxPx, action.dyPx)
                    is FloatingNavAction.Released -> {
                        if (!action.moved && navState.isTap(action.moved, action.travelledPx)) {
                            navState.open()
                        } else {
                            navState.released(action.moved)
                        }
                    }
                    FloatingNavAction.FoldBack -> navState.fold()
                    FloatingNavAction.Interaction -> navState
                    is FloatingNavAction.MetricsChanged -> navState.copy(metrics = action.metrics)
                }
            },
            modifier = Modifier.fillMaxSize(),
        )
    }
}

/** 悬浮导航的两个目标页。 */
private enum class NavTab(val titleRes: Int) {
    CHAT(R.string.nav_chat),
    SETTINGS(R.string.settings_title),
}

/**
 * 把下载好的 APK 交给系统安装器。
 *
 * 用 FileProvider 暴露缓存目录里的文件，Android 7 起不能再直接传 file:// 路径。
 */
private fun installApk(context: android.content.Context, path: String) {
    val file = File(path)
    if (!file.exists()) return
    val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
    val intent = Intent(Intent.ACTION_VIEW).apply {
        setDataAndType(uri, "application/vnd.android.package-archive")
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    }
    context.startActivity(intent)
}
