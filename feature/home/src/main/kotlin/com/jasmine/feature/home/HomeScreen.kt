package com.jasmine.feature.home

import android.content.Intent
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Menu
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import androidx.core.net.toUri
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.jasmine.core.designsystem.floating.FloatingActionItem
import com.jasmine.core.designsystem.floating.FloatingTopBar
import com.jasmine.core.designsystem.floating.nav.FloatingNav
import com.jasmine.core.designsystem.floating.nav.FloatingNavAction
import com.jasmine.core.designsystem.floating.nav.FloatingNavBarStyle
import com.jasmine.core.designsystem.floating.nav.FloatingNavState
import com.jasmine.core.designsystem.floating.nav.FloatingNavStyle
import com.jasmine.core.designsystem.floating.nav.NavIcons
import com.jasmine.core.ui.HandlePendingEffects
import com.jasmine.core.ui.asString
import com.jasmine.domain.model.ChatConversationSummary
import com.jasmine.domain.model.NavigationStyle
import kotlinx.coroutines.launch
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

@Composable
internal fun HomeScreen(
    viewModel: HomeViewModel = hiltViewModel(),
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    state.linuxPrompt?.let { prompt ->
        LinuxCommandDialog(prompt) { allow ->
            viewModel.onEvent(HomeUiEvent.ResolveLinux(prompt.id, allow))
        }
    }
    state.pinPrompt?.let { prompt ->
        PinBeforeCompactionDialog(prompt) { selected ->
            viewModel.onEvent(HomeUiEvent.ResolvePins(prompt.id, selected))
        }
    }
    val snackbarHostState = remember { SnackbarHostState() }
    val context = LocalContext.current

    var sidebarOpen by rememberSaveable { mutableStateOf(false) }
    val drawerProgress = remember { Animatable(0f) }
    val coroutineScope = rememberCoroutineScope()
    LaunchedEffect(Unit) {
        if (sidebarOpen) drawerProgress.snapTo(1f)
    }

    val openSidebar: () -> Unit = {
        sidebarOpen = true
        coroutineScope.launch {
            drawerProgress.animateTo(
                targetValue = 1f,
                animationSpec = spring(
                    dampingRatio = 0.85f,
                    stiffness = Spring.StiffnessMediumLow,
                ),
            )
        }
    }
    val closeSidebar: () -> Unit = {
        sidebarOpen = false
        coroutineScope.launch {
            drawerProgress.animateTo(
                targetValue = 0f,
                animationSpec = spring(
                    dampingRatio = 0.85f,
                    stiffness = Spring.StiffnessMediumLow,
                ),
            )
        }
    }

    // 侧边栏打开时系统返回先收起侧边栏。
    BackHandler(enabled = sidebarOpen) {
        closeSidebar()
    }

    // 系统返回：设置页先退回聊天页，避免直接退出应用
    BackHandler(enabled = state.isSettingsOpen && !sidebarOpen) {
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

    BoxWithConstraints(
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background),
    ) {
        val density = LocalDensity.current
        val drawerWidth = minOf(maxWidth * 0.82f, 320.dp)
        val drawerWidthPx = with(density) { drawerWidth.toPx() }
        val mainShape = RoundedCornerShape(28.dp)
        val scrimInteraction = remember { MutableInteractionSource() }

        Box(
            modifier = Modifier
                .fillMaxSize()
                .pointerInput(drawerWidthPx) {
                    val edgeSlopPx = 36.dp.toPx()
                    var dragging = false
                    detectHorizontalDragGestures(
                        onDragStart = { offset ->
                            dragging = offset.x <= edgeSlopPx || drawerProgress.value > 0.01f
                        },
                        onHorizontalDrag = { change, dragAmount ->
                            if (!dragging) return@detectHorizontalDragGestures
                            change.consume()
                            val next = (drawerProgress.value + dragAmount / drawerWidthPx)
                                .coerceIn(0f, 1f)
                            coroutineScope.launch { drawerProgress.snapTo(next) }
                        },
                        onDragEnd = {
                            if (dragging) {
                                dragging = false
                                val open = drawerProgress.value >= 0.35f
                                sidebarOpen = open
                                coroutineScope.launch {
                                    drawerProgress.animateTo(
                                        targetValue = if (open) 1f else 0f,
                                        animationSpec = spring(
                                            dampingRatio = 0.85f,
                                            stiffness = Spring.StiffnessMediumLow,
                                        ),
                                    )
                                }
                            }
                        },
                        onDragCancel = {
                            if (dragging) {
                                dragging = false
                                coroutineScope.launch {
                                    drawerProgress.animateTo(
                                        targetValue = if (sidebarOpen) 1f else 0f,
                                        animationSpec = spring(
                                            dampingRatio = 0.85f,
                                            stiffness = Spring.StiffnessMediumLow,
                                        ),
                                    )
                                }
                            }
                        },
                    )
                },
        ) {
            // 主界面层：右移 + 缩小 + 轻微变暗，形成向后退的纵深感。
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .graphicsLayer {
                        val progress = drawerProgress.value
                        scaleX = 1f - 0.12f * progress
                        scaleY = 1f - 0.12f * progress
                        transformOrigin = TransformOrigin(0.5f, 0.5f)
                        alpha = 1f - 0.06f * progress
                        shadowElevation = 18f * progress
                        shape = if (progress > 0.001f) mainShape else RectangleShape
                        clip = progress > 0.001f
                    },
            ) {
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
                    onSaveConfig = { config -> viewModel.onEvent(HomeUiEvent.SaveConfig(config)) },
                    onSaveModelProfile = { profile, previousId ->
                        viewModel.onEvent(HomeUiEvent.SaveModelProfile(profile, previousId))
                    },
                    onSaveCompaction = { id, settings ->
                        viewModel.onEvent(HomeUiEvent.SaveCompactionSettings(id, settings))
                    },
                    onDeleteModelProfile = { id ->
                        viewModel.onEvent(HomeUiEvent.DeleteModelProfile(id))
                    },
                    onSelectModel = { profile ->
                        viewModel.onEvent(HomeUiEvent.SelectModel(profile))
                    },
                    onSelectReasoningEffort = { effort ->
                        viewModel.onEvent(HomeUiEvent.SelectReasoningEffort(effort))
                    },
                    onLoadReasoningEffortTable = viewModel::reasoningEffortTable,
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
                    onExportCrashLogs = { viewModel.onEvent(HomeUiEvent.ExportCrashLogs) },
                    onExportAppLogs = { viewModel.onEvent(HomeUiEvent.ExportAppLogs) },
                    onRefreshAppLogs = { viewModel.onEvent(HomeUiEvent.RefreshAppLogs) },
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

                // 左上角悬浮按钮：打开左侧边栏（设置页不显示，避免遮住页面标题）。
                if (!state.isSettingsOpen) {
                    FloatingTopBar(
                        items = listOf(
                            FloatingActionItem(
                                id = "sidebar",
                                contentDescription = "侧边栏",
                                icon = Icons.Filled.Menu,
                                onClick = openSidebar,
                            ),
                        ),
                        modifier = Modifier.align(Alignment.TopStart),
                        style = surfaceFloatingStyle(),
                    )
                }
            }

            // 遮罩：位于主界面之上、侧边栏之下；仅打开时拦截点击，避免关闭状态挡住主界面交互。
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .graphicsLayer { alpha = drawerProgress.value }
                    .background(Color.Black.copy(alpha = 0.32f))
                    .then(
                        if (sidebarOpen) {
                            Modifier.clickable(
                                interactionSource = scrimInteraction,
                                indication = null,
                            ) { closeSidebar() }
                        } else {
                            Modifier
                        },
                    ),
            )

            // 侧边栏：从左侧滑出，绘制在主界面前方；展示历史会话管理与新建对话入口。
            Surface(
                modifier = Modifier
                    .width(drawerWidth)
                    .fillMaxHeight()
                    .graphicsLayer {
                        translationX = -drawerWidthPx * (1f - drawerProgress.value)
                    },
                shape = RoundedCornerShape(topEnd = 24.dp, bottomEnd = 24.dp),
                color = MaterialTheme.colorScheme.surface,
                shadowElevation = 18.dp,
            ) {
                SidebarContent(
                    conversations = state.conversations,
                    onNewConversation = {
                        closeSidebar()
                        viewModel.onEvent(HomeUiEvent.NewConversation)
                    },
                    onOpenConversation = { id ->
                        // 切换历史对话先立即收起侧边栏并进入聊天页，内容由 ViewModel 后台加载。
                        sidebarOpen = false
                        coroutineScope.launch { drawerProgress.snapTo(0f) }
                        viewModel.onEvent(HomeUiEvent.OpenConversation(id))
                    },
                    onDeleteConversation = { id ->
                        viewModel.onEvent(HomeUiEvent.DeleteConversation(id))
                    },
                )
            }

            // 全局提示条：放在根层最上方，聊天页与设置页的 ShowMessage 效果都能被看到。
            SnackbarHost(
                hostState = snackbarHostState,
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .navigationBarsPadding()
                    .padding(horizontal = 16.dp, vertical = 96.dp),
            )
        }
    }
}

@Composable
private fun SidebarContent(
    conversations: List<ChatConversationSummary>,
    onNewConversation: () -> Unit,
    onOpenConversation: (String) -> Unit,
    onDeleteConversation: (String) -> Unit,
) {
    val onSurface = MaterialTheme.colorScheme.onSurface
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    Column(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding()
            .navigationBarsPadding(),
    ) {
        Text(
            text = "历史对话",
            color = onSurface,
            fontSize = 17.sp,
            modifier = Modifier.padding(start = 20.dp, top = 18.dp, bottom = 10.dp),
        )
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 4.dp)
                .background(
                    MaterialTheme.colorScheme.surfaceContainerHigh,
                    RoundedCornerShape(14.dp),
                )
                .clickable(onClick = onNewConversation)
                .padding(horizontal = 14.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                imageVector = Icons.Filled.Add,
                contentDescription = null,
                tint = onSurface,
                modifier = Modifier.padding(end = 8.dp),
            )
            Text(text = "新建对话", color = onSurface, fontSize = 15.sp)
        }
        if (conversations.isEmpty()) {
            Box(
                modifier = Modifier.fillMaxWidth().weight(1f),
                contentAlignment = Alignment.Center,
            ) {
                Text(text = "暂无历史对话", color = muted, fontSize = 13.sp)
            }
        } else {
            LazyColumn(
                modifier = Modifier.fillMaxWidth().weight(1f),
                contentPadding = PaddingValues(vertical = 6.dp),
            ) {
                items(conversations, key = { it.id }) { conversation ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onOpenConversation(conversation.id) }
                            .padding(start = 20.dp, end = 8.dp, top = 10.dp, bottom = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = conversation.title,
                                color = onSurface,
                                fontSize = 15.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = "${formatConversationTime(conversation.updatedAt)} · ${conversation.messageCount} 条消息",
                                color = muted,
                                fontSize = 11.sp,
                            )
                        }
                        IconButton(onClick = { onDeleteConversation(conversation.id) }) {
                            Icon(
                                imageVector = Icons.Filled.Delete,
                                contentDescription = "删除对话",
                                tint = muted,
                            )
                        }
                    }
                }
            }
        }
    }
}

private fun formatConversationTime(timestamp: Long): String =
    SimpleDateFormat("MM-dd HH:mm", Locale.getDefault()).format(Date(timestamp))

/** 悬浮导航的两个目标页。 */
private enum class NavTab(val titleRes: Int) {    CHAT(R.string.nav_chat),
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
