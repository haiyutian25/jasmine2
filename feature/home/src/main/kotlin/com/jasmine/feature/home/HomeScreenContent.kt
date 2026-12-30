package com.jasmine.feature.home

import android.util.Log
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloat as animateFloatValue
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.layout.LazyLayoutCacheWindow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.hrm.markdown.parser.MarkdownParserConfig
import com.hrm.markdown.renderer.Markdown
import com.hrm.markdown.renderer.MarkdownDefaults
import com.jasmine.core.designsystem.JasmineTheme
import com.jasmine.core.designsystem.floating.FloatingActionItem
import com.jasmine.core.designsystem.floating.FloatingTopBar
import com.jasmine.core.designsystem.floating.FloatingTopBarStyle
import com.jasmine.core.ui.asString
import com.jasmine.domain.model.AppLanguage
import com.jasmine.domain.model.AppTheme
import com.jasmine.domain.model.ChatModelProfile
import com.jasmine.domain.model.ChatProviderConfig
import com.jasmine.domain.model.ChatReasoningEffortTable
import com.jasmine.domain.model.ChatRole
import com.jasmine.domain.model.NavigationStyle
import com.openui.compose.OpenUIActionEvent
import com.openui.compose.OpenUILibrary
import com.openui.compose.OpenUIView
import com.openui.compose.rememberOpenUIState
import com.openui.intelligentui.IntelligentUI
import com.openui.intelligentui.IntelligentUITheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import kotlin.coroutines.coroutineContext
import kotlinx.coroutines.launch

/** 顶部悬浮按钮的统一外观：浅色面板 + 轻阴影，聊天页与设置页共用。 */
@Composable
internal fun surfaceFloatingStyle(): FloatingTopBarStyle = FloatingTopBarStyle(
    containerColor = MaterialTheme.colorScheme.surface.copy(alpha = 0.94f),
    contentColor = MaterialTheme.colorScheme.onSurface,
    elevation = 6.dp,
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun HomeScreenContent(
    state: HomeUiState,
    onInputChange: (String) -> Unit,
    onSend: () -> Unit,
    onNewConversation: () -> Unit,
    onSendPrompt: (String) -> Unit,
    onChatUiStateChanged: (Long, String) -> Unit,
    onCancel: () -> Unit,
    onAddAttachment: (String) -> Unit,
    onRemoveAttachment: (Int) -> Unit,
    onSaveConfig: (ChatProviderConfig) -> Unit,
    onSaveModelProfile: (ChatModelProfile, String?) -> Unit = { _, _ -> },
    onDeleteModelProfile: (String) -> Unit = {},
    onSelectModel: (ChatModelProfile) -> Unit = {},
    onSelectReasoningEffort: (String) -> Unit = {},
    onOpenSettings: () -> Unit,
    onDismissSettings: () -> Unit,
    onSelectNavigationStyle: (NavigationStyle) -> Unit,
    onSelectAppTheme: (AppTheme) -> Unit,
    onSelectAppLanguage: (AppLanguage) -> Unit,
    onCheckForUpdate: () -> Unit,
    onDownloadUpdate: () -> Unit,
    onCancelUpdateDownload: () -> Unit,
    onInstallUpdate: (String) -> Unit,
    onExportCrashLogs: () -> Unit = {},
    onExportAppLogs: () -> Unit = {},
    onRefreshAppLogs: () -> Unit = {},
    onDismissError: () -> Unit,
    onRecoverBlockedActions: () -> Unit,
    onLoadReasoningEffortTable: (String, String, String) -> ChatReasoningEffortTable = {
            _, _, _ -> ChatReasoningEffortTable(provider = "", defaultValue = "", options = emptyList())
    },
) {
    val colorScheme = MaterialTheme.colorScheme
    val background = colorScheme.background
    val boxColor = colorScheme.surfaceContainerHigh
    val lineColor = colorScheme.outlineVariant
    val fgColor = colorScheme.onSurface
    val mutedColor = colorScheme.onSurfaceVariant
    val context = LocalContext.current

    var showSheet by rememberSaveable { mutableStateOf(false) }
    var showModelSheet by rememberSaveable { mutableStateOf(false) }
    val composerModelName = state.config.model.trim().ifBlank { "未配置模型" }
    val composerEffortTable = remember(state.config.protocol, state.config.baseUrl, state.config.model, state.modelProfiles) {
        onLoadReasoningEffortTable(state.config.protocol, state.config.baseUrl, state.config.model)
    }
    val composerEffort = state.config.reasoningEffort
        .trim()
        .ifBlank { composerEffortTable.defaultValue }
    var showContextSheet by rememberSaveable { mutableStateOf(false) }
    val activeProfile = state.modelProfiles.firstOrNull {
        it.model == state.config.model || it.id == state.config.model
    }
    val contextFallbackSize = activeProfile?.let { profile ->
        val lengths = profile.contextLengths
            .filter { it > 0 && (profile.maxInputTokens == null || it <= profile.maxInputTokens!!) }
            .distinct()
            .sorted()
        if (lengths.size >= 2) {
            profile.defaultContextLength?.takeIf { it in lengths } ?: lengths.first()
        } else {
            profile.maxInputTokens
        }
    }
    val contextPercent = contextUsagePercent(state.contextUsage, contextFallbackSize)
    var hint by remember { mutableStateOf("") }
    LaunchedEffect(hint) {
        if (hint.isNotEmpty()) {
            delay(2000)
            hint = ""
        }
    }
    LaunchedEffect(state.input) {
        if (hint.isNotEmpty()) hint = ""
    }

    val listState = rememberLazyListState()
    val messages = state.messages
    val last = messages.lastOrNull()
    val coroutineScope = rememberCoroutineScope()
    // 会话加载或回答完成后在后台预热 Markdown 文档，滚回历史消息时直接复用解析结果。
    LaunchedEffect(messages.firstOrNull()?.id, last?.id, last?.isStreaming, messages.size) {
        val snapshot = messages
        withContext(Dispatchers.Default) {
            snapshot.forEach { message ->
                coroutineContext.ensureActive()
                if (
                    message.role == ChatRole.ASSISTANT && !message.isStreaming &&
                    message.content.isNotBlank() && openUiSource(message.content) == null &&
                    MarkdownDocumentCache.get(message.content) == null
                ) {
                    MarkdownDocumentCache.prefetch(message.content)
                }
            }
        }
    }
    var followBottom by rememberSaveable { mutableStateOf(true) }
    var lastMessageSize by remember { mutableStateOf(IntSize.Zero) }
    val isAtBottom by remember {
        derivedStateOf {
            val layout = listState.layoutInfo
            val lastVisible = layout.visibleItemsInfo.lastOrNull()
            layout.totalItemsCount == 0 || (
                lastVisible != null &&
                    lastVisible.index == layout.totalItemsCount - 1 &&
                    lastVisible.offset + lastVisible.size <= layout.viewportEndOffset + 8
                )
        }
    }
    // 用户主动上滑（向后滚动）时暂停自动跟随；回到底部后自动恢复。
    LaunchedEffect(listState) {
        snapshotFlow { listState.isScrollInProgress to listState.lastScrolledBackward }
            .collect { (scrolling, backward) ->
                if (scrolling && backward) followBottom = false
            }
    }
    LaunchedEffect(isAtBottom) {
        if (isAtBottom) followBottom = true
    }
    // 不只监听文本长度：监听最后一条消息容器的布局尺寸变化（Markdown 代码块/公式/图片/表格等高度变化都会触发）。
    LaunchedEffect(last?.id, lastMessageSize, messages.size, followBottom) {
        if (messages.isNotEmpty() && followBottom) {
            listState.scrollToItem(messages.lastIndex, Int.MAX_VALUE)
        }
    }

    Box(Modifier.fillMaxSize()) {
    Box(Modifier.fillMaxSize().background(background)) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding()
                .imePadding(),
        ) {
            if (state.effectRecoveryRequired) {
                RecoveryBanner(onRecoverBlockedActions)
            }
            if (state.isLoadingConversation) {
                ConversationLoadingPlaceholder(
                    modifier = Modifier.fillMaxWidth().weight(1f),
                    color = mutedColor,
                )
            } else if (state.messages.isEmpty()) {
                EmptyChat(
                    modifier = Modifier.fillMaxWidth().weight(1f),
                    color = fgColor,
                )
            } else {
                Box(Modifier.fillMaxWidth().weight(1f)) {
                    LazyColumn(
                        state = listState,
                        modifier = Modifier.fillMaxSize(),
                        contentPadding = PaddingValues(start = 12.dp, end = 12.dp, top = 56.dp, bottom = 8.dp),
                        verticalArrangement = Arrangement.spacedBy(12.dp),
                        cacheWindow = LazyLayoutCacheWindow(
                            aheadFraction = 2f,
                            behindFraction = 3f,
                            isNonScrollCachingEnabled = true,
                        ),
                    ) {
                        items(messages, key = { it.id }) { message ->
                            val isLast = message.id == last?.id
                            Box(
                                Modifier
                                    .fillMaxWidth()
                                    .then(
                                        if (isLast) {
                                            Modifier.onGloballyPositioned { coordinates ->
                                                lastMessageSize = coordinates.size
                                            }
                                        } else {
                                            Modifier
                                        },
                                    ),
                            ) {
                                ChatMessageItem(
                                    message = message,
                                    fgColor = fgColor,
                                    mutedColor = mutedColor,
                                    lineColor = lineColor,
                                    boxColor = boxColor,
                                    onCopyResult = { ok -> hint = if (ok) "已复制" else "复制失败" },
                                    onSendPrompt = onSendPrompt,
                                    onUiStateChange = { uiState ->
                                        onChatUiStateChanged(message.id, uiState)
                                    },
                                )
                            }
                        }
                    }
                    if (!isAtBottom) {
                        Surface(
                            onClick = {
                                followBottom = true
                                coroutineScope.launch {
                                    listState.animateScrollToItem(messages.lastIndex, Int.MAX_VALUE)
                                }
                            },
                            shape = RoundedCornerShape(20.dp),
                            color = MaterialTheme.colorScheme.surface,
                            shadowElevation = 4.dp,
                            modifier = Modifier
                                .align(Alignment.BottomEnd)
                                .padding(end = 16.dp, bottom = 12.dp),
                        ) {
                            Text(
                                text = "回到底部 ↓",
                                color = fgColor,
                                fontSize = 13.sp,
                                modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
                            )
                        }
                    }
                }
            }

            ChatComposer(
                input = state.input,
                attachments = state.attachments,
                sending = state.isSending,
                background = background,
                boxColor = boxColor,
                lineColor = lineColor,
                fgColor = fgColor,
                mutedColor = mutedColor,
                onInputChange = onInputChange,
                onSend = onSend,
                onCancel = onCancel,
                onAddClick = { showSheet = true },
                onRemoveAttachment = onRemoveAttachment,
                modelName = composerModelName,
                levelName = composerEffort,
                contextPercent = contextPercent,
                contextEstimated = state.contextUsage?.isEstimated == true,
                onModelClick = { showModelSheet = true },
                onContextClick = { showContextSheet = true },
            )
            Text(
                text = hint,
                color = mutedColor,
                fontSize = 13.sp,
                textAlign = TextAlign.Center,
                modifier = Modifier.fillMaxWidth().heightIn(min = 20.dp).padding(horizontal = 12.dp),
            )
        }

        FloatingTopBar(
            items = listOf(
                FloatingActionItem(
                    id = "new_chat",
                    contentDescription = "新对话",
                    icon = Icons.Filled.Add,
                    onClick = onNewConversation,
                ),
                FloatingActionItem(
                    id = "settings",
                    contentDescription = stringResource(R.string.settings_title),
                    icon = Icons.Filled.Settings,
                    onClick = onOpenSettings,
                ),
            ),
            modifier = Modifier.align(Alignment.TopEnd),
            style = surfaceFloatingStyle(),
        )

        state.error?.let { error ->
            ErrorBanner(
                message = error.toHomeUiText().asString(context),
                onDismiss = onDismissError,
                modifier = Modifier.align(Alignment.BottomCenter),
            )
        }
    }

    if (showSheet) {
        val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
        val scope = rememberCoroutineScope()
        ModalBottomSheet(
            onDismissRequest = { showSheet = false },
            sheetState = sheetState,
            shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
            containerColor = boxColor,
            contentColor = fgColor,
            dragHandle = {
                Box(
                    Modifier
                        .padding(top = 12.dp, bottom = 20.dp)
                        .size(width = 36.dp, height = 4.dp)
                        .background(mutedColor, RoundedCornerShape(2.dp)),
                )
            },
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .navigationBarsPadding()
                    .padding(start = 16.dp, end = 16.dp, bottom = 24.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                listOf("照片" to "photo", "拍照" to "camera", "文件" to "file").forEach { (label, icon) ->
                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(18.dp))
                            .background(background)
                            .clickable {
                                onAddAttachment(label)
                                scope.launch {
                                    sheetState.hide()
                                    showSheet = false
                                }
                            }
                            .padding(vertical = 18.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        AssetIcon(icon, fgColor, Modifier.size(22.dp), contentDescription = label)
                        Text(label, color = fgColor, fontSize = 16.sp)
                    }
                }
            }
        }
    }
    if (showModelSheet) {
        val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
        ModalBottomSheet(
            onDismissRequest = { showModelSheet = false },
            sheetState = sheetState,
            shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
            containerColor = boxColor,
            contentColor = fgColor,
            dragHandle = {
                Box(
                    Modifier
                        .padding(top = 12.dp, bottom = 20.dp)
                        .size(width = 36.dp, height = 4.dp)
                        .background(mutedColor, RoundedCornerShape(2.dp)),
                )
            },
        ) {
            ModelPickerSheetContent(
                profiles = state.modelProfiles,
                config = state.config,
                effortTable = composerEffortTable,
                boxColor = boxColor,
                background = background,
                fgColor = fgColor,
                mutedColor = mutedColor,
                onSelectModel = onSelectModel,
                onSelectEffort = onSelectReasoningEffort,
                onUpdateContextLength = { profile, tokens ->
                    onSaveModelProfile(
                        profile.copy(maxInputTokens = tokens),
                        profile.id.ifBlank { profile.model }.ifBlank { null },
                    )
                },
            )
        }
    }
    if (showContextSheet) {
        val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
        ModalBottomSheet(
            onDismissRequest = { showContextSheet = false },
            sheetState = sheetState,
            shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
            containerColor = boxColor,
            contentColor = fgColor,
            dragHandle = {
                Box(
                    Modifier
                        .padding(top = 12.dp, bottom = 20.dp)
                        .size(width = 36.dp, height = 4.dp)
                        .background(mutedColor, RoundedCornerShape(2.dp)),
                )
            },
        ) {
            ChatContextSheetContent(
                usage = state.contextUsage,
                fallbackSize = contextFallbackSize,
            )
        }
    }
    // 设置页盖在聊天页上方，而不是替换聊天页：返回时动态 UI 不用重新解析与组合。
    if (state.isSettingsOpen) {
        SettingsRoute(
            state = state,
            onBack = onDismissSettings,
            onSelectNavigationStyle = onSelectNavigationStyle,
            onSelectAppTheme = onSelectAppTheme,
            onSelectAppLanguage = onSelectAppLanguage,
            onCheckForUpdate = onCheckForUpdate,
            onDownloadUpdate = onDownloadUpdate,
            onCancelUpdateDownload = onCancelUpdateDownload,
            onInstallUpdate = onInstallUpdate,
            onSaveModelProfile = onSaveModelProfile,
            onDeleteModelProfile = onDeleteModelProfile,
            onExportCrashLogs = onExportCrashLogs,
            onExportAppLogs = onExportAppLogs,
            onRefreshAppLogs = onRefreshAppLogs,
        )
    }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ChatComposer(
    input: String,
    attachments: List<String>,
    sending: Boolean,
    background: Color,
    boxColor: Color,
    lineColor: Color,
    fgColor: Color,
    mutedColor: Color,
    onInputChange: (String) -> Unit,
    onSend: () -> Unit,
    onCancel: () -> Unit,
    onAddClick: () -> Unit,
    onRemoveAttachment: (Int) -> Unit,
    modelName: String,
    levelName: String,
    contextPercent: Int?,
    contextEstimated: Boolean,
    onModelClick: () -> Unit,
    onContextClick: () -> Unit,
) {
    Column(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp)) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .background(boxColor, RoundedCornerShape(28.dp))
                .border(1.dp, lineColor, RoundedCornerShape(28.dp))
                .padding(8.dp),
        ) {
            if (attachments.isNotEmpty()) {
                FlowRow(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    attachments.forEachIndexed { index, name ->
                        Box(
                            modifier = Modifier
                                .clip(RoundedCornerShape(12.dp))
                                .background(background)
                                .border(1.dp, lineColor, RoundedCornerShape(12.dp))
                                .clickable { onRemoveAttachment(index) }
                                .padding(horizontal = 10.dp, vertical = 4.dp),
                        ) {
                            Text("$name ✕", color = fgColor, fontSize = 14.sp)
                        }
                    }
                }
            }
            BasicTextField(
                value = input,
                onValueChange = onInputChange,
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 160.dp)
                    .padding(horizontal = 12.dp, vertical = 8.dp),
                textStyle = TextStyle(color = fgColor, fontSize = 16.sp, lineHeight = 24.sp),
                cursorBrush = SolidColor(fgColor),
                maxLines = 6,
                decorationBox = { inner ->
                    Box(contentAlignment = Alignment.CenterStart) {
                        if (input.isEmpty()) {
                            Text("有问题，尽管问", color = mutedColor, fontSize = 16.sp)
                        }
                        inner()
                    }
                },
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                CircleIconButton(
                    iconName = "plus",
                    description = "添加附件",
                    onClick = onAddClick,
                    background = Color.Transparent,
                    contentColor = fgColor,
                )
                Spacer(Modifier.weight(1f))
                MainActionButton(
                    sending = sending,
                    canSend = !sending && (input.isNotBlank() || attachments.isNotEmpty()),
                    fgColor = fgColor,
                    lineColor = lineColor,
                    iconColor = background,
                    onSend = onSend,
                    onCancel = onCancel,
                )
            }
            // 对照原型：模型行在输入框内部底部，由顶部 1px 分割线与上方发送区域分开。
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 8.dp)
                    .height(1.dp)
                    .background(mutedColor.copy(alpha = 0.16f)),
            )
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(start = 4.dp, end = 4.dp, top = 6.dp, bottom = 0.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                // 只有模型按钮本身可点击，不再把整行区域作为点击热区。
                Box(
                    modifier = Modifier.weight(1f),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    Row(
                        modifier = Modifier
                            .clip(RoundedCornerShape(12.dp))
                            .clickable(onClick = onModelClick)
                            .padding(horizontal = 6.dp, vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            text = modelName,
                            color = mutedColor,
                            fontSize = 14.sp,
                            lineHeight = 21.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.widthIn(max = 180.dp),
                        )
                        if (levelName.isNotBlank()) {
                            Text(
                                text = "· $levelName",
                                color = mutedColor,
                                fontSize = 14.sp,
                                lineHeight = 21.sp,
                                maxLines = 1,
                            )
                        }
                        Icon(
                            imageVector = Icons.Filled.KeyboardArrowDown,
                            contentDescription = "选择模型与思考程度",
                            tint = mutedColor,
                            modifier = Modifier.size(14.dp),
                        )
                    }
                }
                ContextUsageButton(
                    percent = contextPercent,
                    estimated = contextEstimated,
                    color = mutedColor,
                    onClick = onContextClick,
                )
            }
        }
    }
}

@Composable
private fun ContextUsageButton(
    percent: Int?,
    estimated: Boolean,
    color: Color,
    onClick: () -> Unit,
) {
    val fraction = ((percent ?: 0).coerceIn(0, 100)) / 100f
    Row(
        modifier = Modifier
            .clip(RoundedCornerShape(12.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 8.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Canvas(Modifier.size(18.dp)) {
            val stroke = 2.5.dp.toPx()
            val radius = (size.minDimension - stroke) / 2f
            val center = Offset(size.width / 2f, size.height / 2f)
            drawCircle(
                color = color.copy(alpha = 0.25f),
                radius = radius,
                center = center,
                style = Stroke(stroke),
            )
            if (fraction > 0f) {
                drawArc(
                    color = color,
                    startAngle = -90f,
                    sweepAngle = 360f * fraction,
                    useCenter = false,
                    topLeft = Offset(center.x - radius, center.y - radius),
                    size = Size(radius * 2f, radius * 2f),
                    style = Stroke(stroke, cap = StrokeCap.Round),
                )
            }
        }
        Text(
            text = if (estimated && percent != null) "≈$percent%" else contextPercentText(percent),
            color = color,
            fontSize = 14.sp,
            lineHeight = 21.sp,
        )
    }
}

private fun contextPercentText(percent: Int?): String = if (percent == null) "--" else "$percent%"

@Composable
private fun CircleIconButton(
    iconName: String,
    description: String,
    onClick: () -> Unit,
    background: Color,
    contentColor: Color,
    enabled: Boolean = true,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) 0.88f else 1f, tween(120), label = "icon-press")
    Box(
        modifier = Modifier
            .size(40.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(CircleShape)
            .background(background)
            .clickable(
                enabled = enabled,
                interactionSource = interaction,
                indication = null,
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        AssetIcon(iconName, contentColor, Modifier.size(22.dp), contentDescription = description)
    }
}

@Composable
private fun MainActionButton(
    sending: Boolean,
    canSend: Boolean,
    fgColor: Color,
    lineColor: Color,
    iconColor: Color,
    onSend: () -> Unit,
    onCancel: () -> Unit,
) {
    val enabled = sending || canSend
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) 0.88f else 1f, tween(120), label = "main-press")
    Box(Modifier.size(40.dp), contentAlignment = Alignment.Center) {
        if (sending) {
            CircularProgressIndicator(
                modifier = Modifier.requiredSize(48.dp),
                color = fgColor,
                strokeWidth = 2.dp,
                trackColor = lineColor,
            )
        }
        Box(
            modifier = Modifier
                .size(40.dp)
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                }
                .alpha(if (enabled) 1f else 0.3f)
                .clip(CircleShape)
                .background(fgColor)
                .clickable(
                    enabled = enabled,
                    interactionSource = interaction,
                    indication = null,
                ) {
                    if (sending) onCancel() else onSend()
                },
            contentAlignment = Alignment.Center,
        ) {
            AnimatedContent(
                targetState = sending,
                transitionSpec = {
                    (scaleIn(initialScale = 0.3f) + fadeIn()) togetherWith
                        (scaleOut(targetScale = 0.3f) + fadeOut())
                },
                label = "send-stop",
            ) { isSending ->
                AssetIcon(
                    name = if (isSending) "stop" else "send",
                    tint = iconColor,
                    modifier = Modifier.size(22.dp),
                    contentDescription = if (isSending) "停止生成" else "发送",
                )
            }
        }
    }
}

@Composable
private fun ConversationLoadingPlaceholder(modifier: Modifier = Modifier, color: Color) {
    Column(
        modifier = modifier,
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        CircularProgressIndicator(
            modifier = Modifier.size(24.dp),
            strokeWidth = 2.dp,
            color = color,
        )
        Spacer(Modifier.height(12.dp))
        Text(text = "正在加载对话…", color = color, fontSize = 14.sp)
    }
}

@Composable
private fun EmptyChat(modifier: Modifier = Modifier, color: Color) {
    Column(
        modifier = modifier,
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        JasmineFlower(Modifier.size(132.dp))
        Spacer(Modifier.height(16.dp))
        EmptyTitle("今天想聊点什么？", color)
    }
}

@Composable
private fun EmptyTitle(text: String, color: Color) {
    Row(horizontalArrangement = Arrangement.Center) {
        text.forEachIndexed { index, ch ->
            val anim = remember { Animatable(0f) }
            LaunchedEffect(Unit) {
                delay(index * 80L + 200L)
                anim.animateTo(1f, tween(600, easing = FastOutSlowInEasing))
            }
            Text(
                text = ch.toString(),
                color = color,
                fontSize = 22.sp,
                modifier = Modifier.graphicsLayer {
                    alpha = anim.value
                    translationY = 14.dp.toPx() * (1f - anim.value)
                },
            )
        }
    }
}

@Composable
private fun JasmineFlower(modifier: Modifier = Modifier) {
    val blossom = remember { Animatable(0f) }
    LaunchedEffect(Unit) {
        blossom.animateTo(1f, tween(durationMillis = 2200, easing = LinearEasing))
    }
    val infinite = rememberInfiniteTransition(label = "flower-float")
    val floatV by infinite.animateFloatValue(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(5000, easing = LinearEasing), RepeatMode.Reverse),
        label = "float",
    )
    Canvas(
        modifier = modifier.graphicsLayer {
            translationY = -6.dp.toPx() * floatV
            rotationZ = 8f * floatV
            val s = 1f + 0.04f * floatV
            scaleX = s
            scaleY = s
        },
    ) {
        val unit = size.minDimension / 120f
        val center = Offset(size.width / 2f, size.height / 2f)
        val petal = Path().apply {
            moveTo(center.x, center.y)
            cubicTo(
                center.x - 10f * unit, center.y - 8f * unit,
                center.x - 21f * unit, center.y - 26f * unit,
                center.x - 17f * unit, center.y - 38f * unit,
            )
            cubicTo(
                center.x - 13f * unit, center.y - 50f * unit,
                center.x + 4f * unit, center.y - 51f * unit,
                center.x + 11f * unit, center.y - 43f * unit,
            )
            cubicTo(
                center.x + 19f * unit, center.y - 33f * unit,
                center.x + 13f * unit, center.y - 13f * unit,
                center.x, center.y,
            )
            close()
        }
        val brush = Brush.radialGradient(
            colors = listOf(Color(0xFFE9E7A8), Color(0xFFFBF8E4), Color.White),
            center = center,
            radius = 48f * unit,
        )
        val rings = listOf(Triple(6, 0f, 1.08f), Triple(6, 32f, 0.74f), Triple(3, 12f, 0.4f))
        rings.forEachIndexed { ringIndex, (count, offset, scale) ->
            for (j in 0 until count) {
                val order = ringIndex * 5 + j
                val delayFraction = order * 60f / 2200f
                val local = ((blossom.value - delayFraction) / (1200f / 2200f)).coerceIn(0f, 1f)
                if (local > 0f) {
                    val angle = offset + j * 360f / count
                    withTransform({
                        rotate(angle - 35f * (1f - local), pivot = center)
                        scale(scale * (0.15f + 0.85f * local), scale * (0.15f + 0.85f * local), pivot = center)
                    }) {
                        drawPath(petal, brush = brush, alpha = local)
                        drawPath(petal, color = Color(0xFFCFD2BD), alpha = local, style = Stroke(width = 0.6f * unit))
                    }
                }
            }
        }
        drawCircle(Color(0xFFE6D46A), radius = 3f * unit, center = center)
    }
}

@Composable
private fun ChatMessageItem(
    message: ChatMessageUi,
    fgColor: Color,
    mutedColor: Color,
    lineColor: Color,
    boxColor: Color,
    onCopyResult: (Boolean) -> Unit,
    onSendPrompt: (String) -> Unit,
    onUiStateChange: (String) -> Unit,
) {
    if (message.role == ChatRole.USER) {
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            Box(
                modifier = Modifier
                    .align(Alignment.CenterEnd)
                    .widthIn(max = maxWidth * 0.8f)
                    .background(boxColor, RoundedCornerShape(20.dp))
                    .padding(horizontal = 14.dp, vertical = 8.dp),
            ) {
                Text(message.content, color = fgColor, fontSize = 16.sp, lineHeight = 24.sp)
            }
        }
        return
    }

    val errorColor = MaterialTheme.colorScheme.error
    val byToolCount = remember(message.compactions) {
        message.compactions.filterNot { it.afterAnswer }.groupBy { it.toolsBefore }
    }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        byToolCount[0]?.forEach { card ->
            ChatCompactionCard(card)
        }
        if (message.reasoning.isNotBlank()) {
            ThoughtSection(message, fgColor, mutedColor, lineColor)
        }
        message.toolCards.forEachIndexed { index, card ->
            key(index, card.callId) {
                ToolCard(card, fgColor, mutedColor, lineColor, errorColor)
            }
            byToolCount[index + 1]?.forEach { compaction ->
                ChatCompactionCard(compaction)
            }
        }
        val openUiSource = remember(message.content) { openUiSource(message.content) }
        if (message.content.isNotEmpty()) {
            if (openUiSource != null) {
                OpenUiMessage(
                    source = openUiSource,
                    isStreaming = message.isStreaming,
                    savedState = message.uiState,
                    onSendPrompt = onSendPrompt,
                    onUiStateChange = onUiStateChange,
                )
            } else {
                val cachedDocument = remember(message.content, message.isStreaming) {
                    if (message.isStreaming) null else MarkdownDocumentCache.get(message.content)
                }
                LaunchedEffect(message.content, message.isStreaming) {
                    if (!message.isStreaming && cachedDocument == null) {
                        withContext(Dispatchers.Default) {
                            MarkdownDocumentCache.prefetch(message.content)
                        }
                    }
                }
                if (cachedDocument != null) {
                    Markdown(
                        document = cachedDocument,
                        modifier = Modifier.fillMaxWidth(),
                        colors = MarkdownDefaults.material3Colors(),
                        enableScroll = false,
                    )
                } else {
                    val displayMarkdown = remember(message.content) { markdownForDisplay(message.content) }
                    Markdown(
                        markdown = displayMarkdown,
                        modifier = Modifier.fillMaxWidth(),
                        colors = MarkdownDefaults.material3Colors(),
                        enableScroll = false,
                        isStreaming = message.isStreaming,
                        parserConfig = MarkdownParserConfig.LlmStreaming,
                    )
                }
            }
        } else if (
            message.isStreaming && message.reasoning.isBlank() && message.toolCards.none { it.isRunning } &&
            message.compactions.none { it.isRunning }
        ) {
            ShimmerText("正在等待响应…", mutedColor, fgColor)
        }
        message.compactions.forEach { card ->
            if (card.afterAnswer) ChatCompactionCard(card)
        }
        message.error?.let { error ->
            Text("出错：$error", color = errorColor, fontSize = 14.sp)
        }
        if (!message.isStreaming && message.content.isNotBlank()) {
            Row(Modifier.offset(y = (-4).dp)) {
                CopyActionButton(message.content, fgColor, mutedColor, onCopyResult)
            }
        }
    }
}


/** 助手消息按需显示为动态 UI：识别 OpenUI Lang 程序，普通文本仍按文本渲染。 */
private val OpenUiRootLine = Regex("(?m)^\\s*root\\s*=")

/** 提取 OpenUI Lang 源码（容忍偶发的 Markdown 代码围栏）；不是 OpenUI 程序返回 null。 */
private fun openUiSource(content: String): String? {
    val trimmed = content.trim()
    if (trimmed.isEmpty()) return null
    val source = if (trimmed.startsWith("```")) {
        val firstLineEnd = trimmed.indexOf('\n')
        if (firstLineEnd < 0) return null
        val body = trimmed.substring(firstLineEnd + 1)
        val closing = body.lastIndexOf("```")
        (if (closing >= 0) body.substring(0, closing) else body).trim()
    } else {
        trimmed
    }
    return source.takeIf { OpenUiRootLine.containsMatchIn(it) }
}

@Composable
private fun OpenUiMessage(
    source: String,
    isStreaming: Boolean,
    savedState: String?,
    onSendPrompt: (String) -> Unit,
    onUiStateChange: (String) -> Unit,
) {
    val state = rememberOpenUIState(savedState)
    val uriHandler = LocalUriHandler.current
    // 与示例 App 一致：用 IntelligentUITheme 让动态 UI 跟随当前 App 的深浅主题渲染。
    val darkUi = MaterialTheme.colorScheme.background.luminance() < 0.5f
    IntelligentUITheme(darkTheme = darkUi) {
        OpenUIView(
            source = source,
            isStreaming = isStreaming,
            library = OpenUILibrary.IntelligentUI,
            modifier = Modifier.fillMaxWidth(),
            state = state,
            onAction = { event ->
                when (event) {
                    is OpenUIActionEvent.ContinueConversation -> {
                        val turn = buildString {
                            append(event.message)
                            event.context?.let { append("\nContext: ${it.toJson()}") }
                            event.formState?.takeIf { it.keys.isNotEmpty() }?.let {
                                append("\nForm state: ${it.toJson()}")
                            }
                        }
                        onSendPrompt(turn)
                    }
                    is OpenUIActionEvent.OpenUrl -> runCatching { uriHandler.openUri(event.url) }
                        .onFailure { error -> Log.w("JasmineChat", "打开链接失败：${event.url}", error) }
                    is OpenUIActionEvent.Custom -> Unit
                }
            },
            onError = { errors ->
                errors.forEach { Log.w("JasmineChat", "动态 UI 渲染错误：${it.message}") }
            },
            onStateUpdate = { onUiStateChange(state.toJson()) },
        )
    }
}

@Composable
private fun LeftRuleContent(lineColor: Color, content: @Composable () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(top = 6.dp).height(IntrinsicSize.Min)) {
        Box(Modifier.width(2.dp).fillMaxHeight().background(lineColor))
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f)) { content() }
    }
}

@Composable
private fun ThoughtSection(message: ChatMessageUi, fgColor: Color, mutedColor: Color, lineColor: Color) {
    val running = message.isThinking
    // 已完成的思考重新进入页面时默认折叠，避免从设置返回时先展开再折叠
    var expanded by rememberSaveable(message.id) { mutableStateOf(running) }
    var wasRunning by remember(message.id) { mutableStateOf(running) }
    LaunchedEffect(running) {
        if (!running && wasRunning) {
            delay(350)
            expanded = false
        }
        wasRunning = running
    }
    Column {
        Row(
            modifier = Modifier
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                ) { expanded = !expanded }
                .padding(vertical = 2.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            AtomIcon(running = running, tint = if (running) fgColor else mutedColor)
            if (running) {
                ShimmerText("思考中…", mutedColor, fgColor)
            } else {
                val label = message.reasoningSeconds?.let { "已思考 $it 秒" } ?: "思考过程"
                Text(label, color = mutedColor, fontSize = 14.sp)
            }
        }
        if (expanded) {
            LeftRuleContent(lineColor) {
                Text(
                    text = message.reasoning,
                    color = mutedColor,
                    fontSize = 14.sp,
                    lineHeight = 21.sp,
                )
            }
        }
    }
}

@Composable
private fun AtomIcon(running: Boolean, tint: Color) {
    val rotation = if (running) {
        val infinite = rememberInfiniteTransition(label = "atom-spin")
        val angle by infinite.animateFloatValue(
            initialValue = 0f,
            targetValue = 360f,
            animationSpec = infiniteRepeatable(tween(2000, easing = LinearEasing)),
            label = "angle",
        )
        angle
    } else {
        0f
    }
    AssetIcon(
        name = "atom",
        tint = tint,
        modifier = Modifier.size(18.dp).graphicsLayer { rotationZ = rotation },
        contentDescription = "思考",
    )
}

@Composable
private fun ToolCard(
    card: ChatToolCardUi,
    fgColor: Color,
    mutedColor: Color,
    lineColor: Color,
    errorColor: Color,
) {
    var expanded by remember(card.isRunning) { mutableStateOf(card.isRunning) }
    Column(
        modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                ) { expanded = !expanded },
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            ToolStatusIcon(running = card.isRunning, tint = if (card.isRunning) fgColor else mutedColor)
            if (card.isRunning) {
                ShimmerText(card.title, mutedColor, fgColor, Modifier.weight(1f))
            } else {
                Text(card.title, color = fgColor, fontSize = 14.sp, modifier = Modifier.weight(1f))
            }
            if (card.isRunning) {
                CircularProgressIndicator(
                    modifier = Modifier.size(12.dp),
                    color = fgColor,
                    strokeWidth = 2.dp,
                    trackColor = lineColor,
                )
            } else {
                Text(
                    text = when {
                        card.isError -> "✕"
                        card.status == ToolStatus.CANCELLED -> "–"
                        else -> "✓"
                    },
                    color = when {
                        card.isError -> errorColor
                        card.status == ToolStatus.CANCELLED -> mutedColor
                        else -> Color(0xFF2E9D5B)
                    },
                    fontSize = 14.sp,
                )
            }
        }
        if (expanded && card.detail.isNotBlank()) {
            LeftRuleContent(lineColor) {
                Text(
                    text = card.detail,
                    color = fgColor,
                    fontSize = 13.sp,
                    lineHeight = 20.sp,
                    fontFamily = FontFamily.Monospace,
                    maxLines = 8,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun ToolStatusIcon(running: Boolean, tint: Color) {
    val pulse = if (running) {
        val infinite = rememberInfiniteTransition(label = "tool-pulse")
        val value by infinite.animateFloatValue(
            initialValue = 1f,
            targetValue = 0.5f,
            animationSpec = infiniteRepeatable(tween(800), RepeatMode.Reverse),
            label = "pulse",
        )
        value
    } else {
        1f
    }
    AssetIcon(
        name = "tool",
        tint = tint,
        modifier = Modifier.size(17.dp).graphicsLayer { alpha = pulse },
        contentDescription = "工具",
    )
}

@Composable
private fun CopyActionButton(
    content: String,
    fgColor: Color,
    mutedColor: Color,
    onResult: (Boolean) -> Unit,
) {
    val clipboard = LocalClipboardManager.current
    var copied by remember { mutableStateOf(false) }
    val scale = remember { Animatable(1f) }
    val scope = rememberCoroutineScope()
    val tint by animateColorAsState(if (copied) fgColor else mutedColor, label = "copy-tint")
    Box(
        modifier = Modifier
            .size(34.dp)
            .graphicsLayer {
                scaleX = scale.value
                scaleY = scale.value
            }
            .clip(RoundedCornerShape(8.dp))
            .clickable {
                val ok = runCatching { clipboard.setText(AnnotatedString(content)) }.isSuccess
                onResult(ok)
                if (ok) {
                    copied = true
                    scope.launch {
                        scale.snapTo(1.35f)
                        scale.animateTo(1f, spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium))
                        delay(1200)
                        copied = false
                    }
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        AssetIcon("copy", tint, Modifier.size(18.dp), contentDescription = "复制")
    }
}

@Composable
private fun ShimmerText(
    text: String,
    mutedColor: Color,
    fgColor: Color,
    modifier: Modifier = Modifier,
    fontSize: TextUnit = 14.sp,
) {
    val transition = rememberInfiniteTransition(label = "shimmer")
    val phase by transition.animateFloatValue(
        initialValue = -1f,
        targetValue = 2f,
        animationSpec = infiniteRepeatable(tween(1600, easing = LinearEasing)),
        label = "phase",
    )
    val brush = Brush.linearGradient(
        colors = listOf(mutedColor, fgColor, mutedColor),
        start = Offset(phase * 300f, 0f),
        end = Offset(phase * 300f + 120f, 0f),
    )
    Text(text = text, modifier = modifier, style = TextStyle(fontSize = fontSize, brush = brush))
}

@Composable
private fun RecoveryBanner(onRecover: () -> Unit) {
    Surface(
        color = MaterialTheme.colorScheme.surfaceVariant,
        modifier = Modifier.fillMaxWidth().padding(bottom = 4.dp),
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "动作队列需要恢复，请先处理已排队动作",
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.weight(1f),
            )
            TextButton(onClick = onRecover) { Text("恢复动作队列") }
        }
    }
}

@Composable
private fun ErrorBanner(
    message: String,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(
        color = MaterialTheme.colorScheme.surface,
        shape = RoundedCornerShape(16.dp),
        shadowElevation = 8.dp,
        modifier = modifier.padding(horizontal = 16.dp, vertical = 12.dp),
    ) {
        Row(
            modifier = Modifier.padding(start = 16.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = message,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.error,
                modifier = Modifier.padding(vertical = 8.dp),
            )
            TextButton(onClick = onDismiss) { Text("知道了") }
        }
    }
}

@Preview
@Composable
private fun HomeContentPreview() {
    JasmineTheme {
        HomeScreenContent(
            state = HomeUiState(
                messages = listOf(
                    ChatMessageUi(id = 1, role = ChatRole.USER, content = "你好"),
                    ChatMessageUi(
                        id = 2,
                        role = ChatRole.ASSISTANT,
                        content = "你好，有什么可以帮你？",
                    ),
                ),
            ),
            onInputChange = {},
            onSend = {},
            onNewConversation = {},
            onSendPrompt = {},
            onChatUiStateChanged = { _, _ -> },
            onCancel = {},
            onAddAttachment = {},
            onRemoveAttachment = {},
            onSaveConfig = {},
            onSaveModelProfile = { _, _ -> },
            onDeleteModelProfile = {},
            onSelectModel = {},
            onSelectReasoningEffort = {},
            onOpenSettings = {},
            onDismissSettings = {},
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
