package com.jasmine.feature.home

import android.os.SystemClock
import androidx.annotation.MainThread
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.jasmine.core.common.AppError
import com.jasmine.core.common.AppResult
import com.jasmine.core.common.IoDispatcher
import com.jasmine.core.logger.Logger
import com.jasmine.core.ui.EffectKind
import com.jasmine.core.ui.EnqueueOutcome
import com.jasmine.core.ui.PendingEffect
import com.jasmine.core.ui.decideEffectEnqueue
import com.jasmine.domain.model.AppLanguage
import com.jasmine.domain.model.AppTheme
import com.jasmine.domain.model.ChatCompactionPhase
import com.jasmine.domain.model.ChatDeltaKind
import com.jasmine.domain.model.ChatModelProfile
import com.jasmine.domain.model.ChatReasoningEffortTable
import com.jasmine.domain.model.ChatRole
import com.jasmine.domain.model.ChatStreamEvent
import com.jasmine.domain.model.NavigationStyle
import com.jasmine.domain.repository.AgentChatRepository
import com.jasmine.domain.repository.AppLanguageRepository
import com.jasmine.domain.repository.AppLogRepository
import com.jasmine.domain.repository.CrashLogRepository
import com.jasmine.domain.repository.UiPreferencesRepository
import com.jasmine.domain.usecase.CheckForUpdateUseCase
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.concurrent.atomic.AtomicLong
import javax.inject.Inject

/** 保留用户原文，附件标签只作为消息内容发送。 */
internal fun composerMessage(input: String, attachments: List<String>): String {
    val files = attachments.joinToString(" ") { "[$it]" }
    return listOf(files, input.trim()).filter { it.isNotBlank() }.joinToString("\n")
}

@HiltViewModel
internal class HomeViewModel @Inject constructor(
    private val uiPreferencesRepository: UiPreferencesRepository,
    private val appLanguageRepository: AppLanguageRepository,
    private val checkForUpdateUseCase: CheckForUpdateUseCase,
    private val agentChatRepository: AgentChatRepository,
    private val crashLogRepository: CrashLogRepository,
    private val appLogRepository: AppLogRepository,
    @IoDispatcher private val ioDispatcher: CoroutineDispatcher,
    private val logger: Logger,
) : ViewModel() {
    private val _uiState = MutableStateFlow(
        HomeUiState(
            currentVersion = checkForUpdateUseCase.currentVersionName(),
        ),
    )
    val uiState: StateFlow<HomeUiState> = _uiState.asStateFlow()

    private val effectIds = AtomicLong()
    private val messageIds = AtomicLong()
    private var updateJob: Job? = null
    private var downloadJob: Job? = null
    private var crashExportJob: Job? = null
    private var logExportJob: Job? = null
    private var conversationLoadJob: Job? = null
    private var conversationListJob: Job? = null
    private var conversationListGeneration = 0L
    private val deletingConversations = mutableSetOf<String>()
    private var chatJob: Job? = null
    private var activeAssistantId: Long? = null
    private var reasoningMessageId: Long? = null
    private var reasoningStartedAt: Long? = null
    private var reasoningElapsedMs = 0L
    private var currentConversationId: String? = null
    private val toolStartedAt = mutableMapOf<String, Long>()
    private val compactionStartedAt = mutableMapOf<Long, Long>()
    private var pendingPins: ChatStreamEvent.PinRequest? = null
    private var pendingLinux: ChatStreamEvent.LinuxRequest? = null

    /** 待安装的 APK 路径；界面取走并拉起安装器后置空。 */
    val pendingInstall = MutableStateFlow<String?>(null)

    init {
        // 上次留下的安装包在这里清掉：安装器读完就不会再用它了，留着只会一直占空间。
        checkForUpdateUseCase.clearDownloadedApks()
        dispatch(HomeMutation.ConfigLoaded(agentChatRepository.loadConfig()))
        dispatch(HomeMutation.ModelProfilesLoaded(agentChatRepository.listModelProfiles()))
        refreshConversations()
        dispatch(HomeMutation.CrashReportsLoaded(crashLogRepository.listCrashes()))
        dispatch(HomeMutation.AppLogsLoaded(appLogRepository.listLogFiles(), appLogRepository.engineInfo()))
        // 语言由系统按应用保存，没有 Flow：启动时读一次，切换时 Activity 会重建
        dispatch(HomeMutation.AppLanguageLoaded(appLanguageRepository.current()))
        viewModelScope.launch {
            uiPreferencesRepository.navigationStyle.collect { style ->
                dispatch(HomeMutation.NavigationStyleLoaded(style))
            }
        }
        viewModelScope.launch {
            uiPreferencesRepository.appTheme.collect { theme ->
                dispatch(HomeMutation.AppThemeLoaded(theme))
            }
        }
    }

    @MainThread
    fun onEvent(event: HomeUiEvent) {
        when (event) {
            is HomeUiEvent.ChatInputChanged -> dispatch(HomeMutation.ChatInputChanged(event.text))
            HomeUiEvent.SendMessage -> sendMessage()
            HomeUiEvent.CancelGeneration -> cancelGeneration()
            is HomeUiEvent.ResolveLinux -> {
                if (uiState.value.linuxPrompt?.id != event.promptId) return
                val request = pendingLinux ?: return
                pendingLinux = null
                dispatch(HomeMutation.LinuxPromptChanged(null))
                request.respond(event.allow)
            }
            is HomeUiEvent.ResolvePins -> {
                if (uiState.value.pinPrompt?.id != event.promptId) return
                val request = pendingPins ?: return
                pendingPins = null
                dispatch(HomeMutation.PinPromptChanged(null))
                request.respond(event.selected)
            }
            HomeUiEvent.NewConversation -> newConversation()
            is HomeUiEvent.OpenConversation -> openConversation(event.id)
            is HomeUiEvent.DeleteConversation -> deleteConversation(event.id)
            is HomeUiEvent.AddAttachment -> dispatch(HomeMutation.ChatAttachmentAdded(event.name))
            is HomeUiEvent.RemoveAttachment -> dispatch(HomeMutation.ChatAttachmentRemoved(event.index))
            is HomeUiEvent.SaveConfig -> {
                agentChatRepository.saveConfig(event.config)
                dispatch(HomeMutation.ConfigSaved(event.config))
            }
            is HomeUiEvent.SaveModelProfile -> saveModelProfile(event.profile, event.previousId)
            is HomeUiEvent.SaveCompactionSettings -> saveCompactionSettings(event)
            is HomeUiEvent.DeleteModelProfile -> deleteModelProfile(event.id)
            is HomeUiEvent.SelectModel -> selectModel(event.profile)
            is HomeUiEvent.SelectReasoningEffort -> selectReasoningEffort(event.effort)
            is HomeUiEvent.SendPrompt -> sendPrompt(event.text)
            is HomeUiEvent.ChatUiStateChanged -> dispatch(HomeMutation.ChatUiStateUpdated(event.id, event.state))
            HomeUiEvent.OpenSettings -> dispatch(HomeMutation.SettingsOpened)
            HomeUiEvent.DismissSettings -> dispatch(HomeMutation.SettingsDismissed)
            is HomeUiEvent.SetNavigationStyle -> saveNavigationStyle(event.style)
            is HomeUiEvent.SetAppTheme -> saveAppTheme(event.theme)
            is HomeUiEvent.SetAppLanguage -> saveAppLanguage(event.language)
            HomeUiEvent.CheckForUpdate -> checkForUpdate()
            HomeUiEvent.DownloadUpdate -> downloadUpdate()
            HomeUiEvent.CancelUpdateDownload -> cancelDownload()
            is HomeUiEvent.InstallUpdate -> installUpdate(event.path)
            HomeUiEvent.ExportCrashLogs -> exportCrashLogs()
            HomeUiEvent.RefreshAppLogs -> refreshAppLogs()
            HomeUiEvent.ExportAppLogs -> exportAppLogs()
            HomeUiEvent.DismissError -> dispatch(HomeMutation.ErrorCleared)
            HomeUiEvent.RecoverBlockedActions -> dispatch(HomeMutation.BlockedActionsRecovered)
            is HomeUiEvent.EffectHandleFailed -> logger.warn(
                "Effect handling failed: id=${event.id}, kind=${event.failure}",
            )
            is HomeUiEvent.EffectConsumed -> dispatch(HomeMutation.EffectConsumed(event.id))
        }
    }

    /** 发送当前输入（含附件标签）：调用 Rust Agent 的流式会话，增量、思考与工具卡片实时写入助手消息。 */
    private fun sendMessage() {
        val state = uiState.value
        if (state.isLoadingConversation) return
        val message = composerMessage(state.input, state.attachments)
        if (message.isEmpty() || state.isSending) return
        startSending(message, SendSource.COMPOSER)
    }

    /** 组件动作发起的下一轮消息：不依赖输入框内容，直接以动作文本发送。 */
    private fun sendPrompt(text: String) {
        val message = text.trim()
        if (message.isEmpty() || uiState.value.isSending || uiState.value.isLoadingConversation) return
        startSending(message, SendSource.COMPONENT_ACTION)
    }

    private fun startSending(message: String, source: SendSource) {
        val conversationId = currentConversationId
        if (conversationId in deletingConversations) return
        val state = uiState.value
        val config = state.config
        if (!config.isConfigured) {
            enqueueEffect(
                key = "home.chat.configMissing",
                effect = HomeUiEffect.ShowMessage(
                    com.jasmine.core.ui.UiText.RawString("请先在设置 → 模型配置中填写模型信息"),
                ),
            )
            return
        }
        val userId = messageIds.getAndIncrement()
        val assistantId = messageIds.getAndIncrement()
        dispatch(HomeMutation.ChatSendStarted(userId, assistantId, message, source))
        activeAssistantId = assistantId
        reasoningMessageId = null
        reasoningStartedAt = null
        reasoningElapsedMs = 0L
        toolStartedAt.clear()
        compactionStartedAt.clear()
        chatJob = viewModelScope.launch {
            try {
                agentChatRepository.stream(conversationId, message, config).collect { event ->
                    if (activeAssistantId != assistantId) return@collect
                    when (event) {
                        is ChatStreamEvent.ConversationStarted -> {
                            if (currentConversationId != null && currentConversationId != event.id) {
                                dispatch(HomeMutation.ContextUsageUpdated(null))
                            }
                            currentConversationId = event.id
                        }
                        is ChatStreamEvent.ContextUsage -> {
                            dispatch(HomeMutation.ContextUsageUpdated(event.usage))
                        }
                        is ChatStreamEvent.LinuxRequest -> {
                            finishReasoning(assistantId)
                            pendingLinux = event
                            val prompt = LinuxPrompt(messageIds.getAndIncrement(), event.command, event.purpose)
                            dispatch(HomeMutation.LinuxPromptChanged(prompt))
                        }
                        is ChatStreamEvent.PinRequest -> {
                            finishReasoning(assistantId)
                            pendingPins = event
                            val prompt = PinPrompt(messageIds.getAndIncrement(), event.manual, event.choices)
                            dispatch(HomeMutation.PinPromptChanged(prompt))
                        }
                        is ChatStreamEvent.Compaction -> {
                            finishReasoning(assistantId)
                            val phase = event.compaction.phase
                            val now = SystemClock.elapsedRealtime()
                            val started = compactionStartedAt.getOrPut(event.compaction.id) { now }
                            val finished = phase == ChatCompactionPhase.COMPLETED ||
                                phase == ChatCompactionPhase.FAILED ||
                                phase == ChatCompactionPhase.CANCELLED
                            val durationMs = if (finished) {
                                compactionStartedAt.remove(event.compaction.id)
                                (now - started).coerceAtLeast(0L)
                            } else {
                                null
                            }
                            dispatch(
                                HomeMutation.ChatCompactionUpdated(
                                    assistantId,
                                    event.compaction,
                                    currentConversationId,
                                    durationMs,
                                ),
                            )
                        }
                        is ChatStreamEvent.Delta -> {
                            if (event.kind == ChatDeltaKind.REASONING) {
                                if (reasoningMessageId != assistantId) {
                                    reasoningMessageId = assistantId
                                    reasoningStartedAt = SystemClock.elapsedRealtime()
                                }
                            } else {
                                finishReasoning(assistantId)
                            }
                            dispatch(HomeMutation.ChatDeltaReceived(assistantId, event.kind, event.text))
                        }
                        is ChatStreamEvent.ToolCall -> {
                            finishReasoning(assistantId)
                            toolStartedAt[event.callId] = SystemClock.elapsedRealtime()
                            dispatch(
                                HomeMutation.ChatToolStarted(assistantId, event.callId, event.name, event.arguments),
                            )
                        }
                        is ChatStreamEvent.ToolResult -> {
                            val durationMs = toolStartedAt.remove(event.callId)?.let {
                                (SystemClock.elapsedRealtime() - it).coerceAtLeast(0L)
                            }
                            dispatch(
                                HomeMutation.ChatToolFinished(
                                    assistantId,
                                    event.callId,
                                    event.output,
                                    event.truncated,
                                    event.isError,
                                    durationMs,
                                ),
                            )
                        }
                        is ChatStreamEvent.Failed -> finishTurn(assistantId, event.message)
                        ChatStreamEvent.Completed -> finishTurn(assistantId)
                    }
                }
                // 即便底层流在未发出终态的情况下关闭，也要收起进行中的卡片。
                finishTurn(assistantId, "对话流意外结束")
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                logger.error("Chat stream failed", error)
                finishTurn(assistantId, error.message ?: "对话失败")
            }
        }
    }

    private fun finishTurn(assistantId: Long, failure: String? = null) {
        if (activeAssistantId != assistantId) return
        pendingLinux = null
        pendingPins = null
        activeAssistantId = null
        finishReasoning(assistantId)
        dispatch(
            if (failure == null) HomeMutation.ChatCompleted(assistantId)
            else HomeMutation.ChatFailed(assistantId, failure),
        )
        refreshConversations()
    }

    /** 同一张思考事件累计各段实际耗时，不计中间的工具执行或上下文压缩。 */
    private fun finishReasoning(assistantId: Long) {
        if (reasoningMessageId != assistantId) return
        val started = reasoningStartedAt ?: return
        reasoningElapsedMs += SystemClock.elapsedRealtime() - started
        val seconds = (reasoningElapsedMs / 1000L).toInt().coerceAtLeast(1)
        reasoningMessageId = null
        reasoningStartedAt = null
        dispatch(HomeMutation.ChatReasoningFinished(assistantId, seconds))
    }

    private fun cancelGeneration(refresh: Boolean = true) {
        val assistantId = activeAssistantId ?: return
        pendingLinux = null
        pendingPins = null
        activeAssistantId = null
        agentChatRepository.cancel()
        chatJob?.cancel()
        chatJob = null
        finishReasoning(assistantId)
        dispatch(HomeMutation.ChatCancelled(assistantId))
        if (refresh) refreshConversations()
    }

    /** 空草稿不占用历史 ID，首条消息发送时在 IO 线程预分配。 */
    private fun newConversation() {
        conversationLoadJob?.cancel()
        cancelGeneration()
        currentConversationId = null
        dispatch(HomeMutation.ConversationCleared)
    }

    /** 打开一条历史会话：先切到聊天页显示加载中，再在后台恢复消息，避免侧边栏卡住。 */
    private fun openConversation(id: String) {
        if (id in deletingConversations) return
        if (uiState.value.isSending) {
            cancelGeneration()
        }
        conversationLoadJob?.cancel()
        logger.info("Open conversation: {}", id)
        activeAssistantId = null
        reasoningMessageId = null
        reasoningStartedAt = null
        reasoningElapsedMs = 0L
        toolStartedAt.clear()
        compactionStartedAt.clear()
        currentConversationId = id
        dispatch(HomeMutation.ConversationLoading)
        conversationLoadJob = viewModelScope.launch {
            val (conversation, usage) = withContext(ioDispatcher) {
                val loaded = agentChatRepository.getConversation(id)
                loaded to loaded?.let { agentChatRepository.getContextUsage(id) }
            }
            if (currentConversationId != id) return@launch
            if (conversation == null) {
                currentConversationId = null
                dispatch(HomeMutation.ConversationCleared)
                enqueueEffect(
                    key = "home.conversation.loadFailed",
                    effect = HomeUiEffect.ShowMessage(
                        com.jasmine.core.ui.UiText.RawString("打开对话失败"),
                    ),
                )
                return@launch
            }
            dispatch(
                HomeMutation.ConversationOpened(
                    id = conversation.id,
                    messages = conversation.messages.map { turn ->
                        ChatMessageUi(
                            id = messageIds.getAndIncrement(),
                            role = turn.role,
                            content = turn.content,
                            reasoning = turn.reasoning,
                            toolCards = turn.toolCalls.map { it.toToolCardUi() },
                        )
                    },
                ),
            )
            dispatch(HomeMutation.ContextUsageUpdated(usage))
        }
    }

    private fun deleteConversation(id: String) {
        if (!deletingConversations.add(id)) return
        conversationListGeneration += 1
        if (currentConversationId == id) {
            conversationLoadJob?.cancel()
            cancelGeneration(refresh = false)
        }
        viewModelScope.launch {
            try {
                val deleted = withContext(ioDispatcher) { agentChatRepository.deleteConversation(id) }
                if (!deleted) {
                    enqueueEffect(
                        key = "home.conversation.deleteFailed",
                        effect = HomeUiEffect.ShowMessage(com.jasmine.core.ui.UiText.RawString("删除对话失败")),
                    )
                    return@launch
                }
                if (currentConversationId == id) {
                    conversationLoadJob?.cancel()
                    currentConversationId = null
                    dispatch(HomeMutation.ConversationCleared)
                }
                dispatch(HomeMutation.ConversationDeleted(id))
                refreshConversations()
            } finally {
                deletingConversations.remove(id)
            }
        }
    }

    /** 仅最近一次读取可更新列表，避免慢查询在删除后把旧摘要放回侧栏。 */
    private fun refreshConversations() {
        conversationListJob?.cancel()
        val generation = ++conversationListGeneration
        conversationListJob = viewModelScope.launch {
            val conversations = withContext(ioDispatcher) { agentChatRepository.listConversations() }
            if (generation != conversationListGeneration) return@launch
            dispatch(
                HomeMutation.ConversationsLoaded(
                    conversations.filterNot { it.id in deletingConversations },
                ),
            )
        }
    }

    /** 供应商设置页按当前协议/端点/模型查询 Rust 思考强度档位表。 */
    fun reasoningEffortTable(protocol: String, baseUrl: String, model: String): ChatReasoningEffortTable =
        agentChatRepository.reasoningEffortTable(protocol, baseUrl, model)

    /** 新增/编辑模型服务商（Rust models.json），并同步激活配置。 */
    private fun saveModelProfile(profile: ChatModelProfile, previousId: String?) {
        val profiles = agentChatRepository.saveModelProfile(profile, previousId)
        logger.info("Model profile saved: {}", profile.id.ifBlank { profile.model })
        dispatch(HomeMutation.ModelProfilesLoaded(profiles))
        dispatch(HomeMutation.ConfigLoaded(agentChatRepository.loadConfig()))
        normalizeActiveReasoningEffort()
        refreshContextAfterModelChange()
    }

    /** 只保存当前模型的摘要设置，不刷新会话用量或更改当前思考档位。 */
    private fun saveCompactionSettings(event: HomeUiEvent.SaveCompactionSettings) {
        val state = uiState.value
        val saved = state.activeProfile?.id == event.modelId &&
            agentChatRepository.saveCompactionSettings(event.modelId, event.settings)
        if (saved) {
            dispatch(HomeMutation.ModelProfilesLoaded(state.modelProfiles.map {
                if (it.id == event.modelId) it.copy(compaction = event.settings) else it
            }))
        }
        val message = if (saved) R.string.context_saved else R.string.context_save_failed
        enqueueEffect(
            key = "home.context.save",
            effect = HomeUiEffect.ShowMessage(com.jasmine.core.ui.UiText.StringResource(message)),
        )
    }

    /** 删除模型服务商；若删的是当前激活模型，Rust/仓库会选下一个或清空配置。 */
    private fun deleteModelProfile(id: String) {
        val profiles = agentChatRepository.deleteModelProfile(id)
        dispatch(HomeMutation.ModelProfilesLoaded(profiles))
        dispatch(HomeMutation.ConfigLoaded(agentChatRepository.loadConfig()))
        normalizeActiveReasoningEffort()
        refreshContextAfterModelChange()
    }

    /** 模型选择弹窗点击某个模型：切换为它并带出默认思考强度。 */
    private fun selectModel(profile: ChatModelProfile) {
        val current = uiState.value.config
        val effort = if (current.model == profile.model && current.reasoningEffort.isNotBlank()) {
            current.reasoningEffort
        } else {
            profile.defaultEffort
        }
        val table = agentChatRepository.reasoningEffortTable(profile.protocol, profile.baseUrl, profile.model)
        val normalized = if (table.options.isEmpty()) {
            effort
        } else {
            effort.takeIf { value -> table.options.any { it.value == value } }
                ?: table.defaultValue.takeIf { value -> table.options.any { it.value == value } }
                ?: table.options.first().value
        }
        val config = profile.toProviderConfig(normalized)
        logger.debug("Select model: {} (protocol={})", profile.model, profile.protocol)
        agentChatRepository.saveConfig(config)
        dispatch(HomeMutation.ConfigSaved(config))
        refreshContextAfterModelChange()
    }

    /** 切换/保存模型后，把不在 Rust 档位表中的思考强度校正为默认/首个合法档位。 */
    private fun normalizeActiveReasoningEffort() {
        val config = uiState.value.config
        val table = agentChatRepository.reasoningEffortTable(config.protocol, config.baseUrl, config.model)
        if (table.options.isEmpty()) return
        val current = config.reasoningEffort.trim()
        if (current.isNotBlank() && table.options.any { it.value == current }) return
        val next = table.defaultValue.takeIf { value -> table.options.any { it.value == value } }
            ?: table.options.first().value
        if (next == config.reasoningEffort) return
        val updated = config.copy(reasoningEffort = next)
        agentChatRepository.saveConfig(updated)
        dispatch(HomeMutation.ConfigSaved(updated))
    }

    /** 模型/上下文窗口变化后清除 Rust 缓存里的旧 contextSize，并重新投影当前会话用量。 */
    private fun refreshContextAfterModelChange() {
        val conversationId = currentConversationId ?: return
        val usage = agentChatRepository.resetContextSize(conversationId)
            ?: agentChatRepository.getContextUsage(conversationId)
        dispatch(HomeMutation.ContextUsageUpdated(usage))
    }

    /** 模型选择弹窗的思考强度子页选择档位。 */
    private fun selectReasoningEffort(effort: String) {
        val config = uiState.value.config.copy(reasoningEffort = effort)
        agentChatRepository.saveConfig(config)
        dispatch(HomeMutation.ConfigSaved(config))
    }

    /**
     * 语言写进系统后 AppCompat 会重建 Activity；重建前先把选择写进状态，
     * 避免重建期间设置页短暂显示旧选项。
     */
    private fun saveAppLanguage(language: AppLanguage) {
        logger.info("App language changed to {}", language.languageTag.ifBlank { "system" })
        dispatch(HomeMutation.AppLanguageLoaded(language))
        appLanguageRepository.set(language)
    }

    /** 主题同样由仓库 Flow 回灌：写入成功后应用根结点会整体换肤。 */
    private fun saveAppTheme(theme: AppTheme) {
        viewModelScope.launch {
            when (val result = uiPreferencesRepository.saveAppTheme(theme)) {
                is AppResult.Success -> Unit
                is AppResult.Failure -> enqueueEffect(
                    key = "home.appTheme.failure",
                    effect = HomeUiEffect.ShowMessage(result.error.toHomeUiText()),
                )
            }
        }
    }

    /**
     * 样式由仓库的 Flow 回灌到 state，所以这里不本地改状态：写入成功后会自然刷新，
     * 写入失败时界面保持旧样式并提示。
     */
    private fun saveNavigationStyle(style: NavigationStyle) {
        viewModelScope.launch {
            when (val result = uiPreferencesRepository.saveNavigationStyle(style)) {
                is AppResult.Success -> Unit
                is AppResult.Failure -> enqueueEffect(
                    key = "home.navigationStyle.failure",
                    effect = HomeUiEffect.ShowMessage(result.error.toHomeUiText()),
                )
            }
        }
    }

    /** 查一次更新：结果分「已是最新」「有新版本」「失败」三档，失败留在页面上可重试。 */
    private fun checkForUpdate() {
        if (updateJob?.isActive == true) return
        checkForUpdateUseCase.clearDownloadedApks()
        dispatch(HomeMutation.UpdateCheckStarted)
        val job = viewModelScope.launch(start = CoroutineStart.LAZY) {
            when (val result = checkForUpdateUseCase()) {
                is AppResult.Success -> dispatch(HomeMutation.UpdateCheckSucceeded(result.data))
                is AppResult.Failure -> dispatch(HomeMutation.UpdateCheckFailed(result.error))
            }
        }
        updateJob = job
        job.start()
    }

    /** 下载新版本的安装包；进度直接写进状态，界面按百分比画进度条。 */
    private fun downloadUpdate() {
        if (downloadJob?.isActive == true) return
        val info = (uiState.value.updateCheck as? UpdateCheckUi.Available)?.info ?: return
        dispatch(HomeMutation.UpdateDownloadStarted)
        val job = viewModelScope.launch(start = CoroutineStart.LAZY) {
            try {
                val result = checkForUpdateUseCase.download(info) { downloaded, total ->
                    dispatch(HomeMutation.UpdateDownloadProgress(downloaded, total))
                }
                when (result) {
                    is AppResult.Success -> dispatch(HomeMutation.UpdateDownloadSucceeded(result.data))
                    is AppResult.Failure -> dispatch(HomeMutation.UpdateDownloadFailed(result.error))
                }
            } catch (cancelled: CancellationException) {
                dispatch(HomeMutation.UpdateDownloadCancelled)
                throw cancelled
            }
        }
        downloadJob = job
        job.start()
    }

    private fun cancelDownload() {
        downloadJob?.cancel()
        downloadJob = null
    }

    private fun installUpdate(path: String) {
        pendingInstall.value = path
    }

    private fun refreshAppLogs() {
        dispatch(HomeMutation.AppLogsLoaded(appLogRepository.listLogFiles(), appLogRepository.engineInfo()))
    }

    /** 先把缓冲日志刷盘，再把全部运行日志解码合并导出到下载目录。 */
    private fun exportAppLogs() {
        if (logExportJob?.isActive == true) return
        logExportJob = viewModelScope.launch {
            withContext(ioDispatcher) { logger.flush() }
            when (val result = appLogRepository.exportLogs()) {
                is AppResult.Success -> {
                    logger.info("Runtime logs exported: {}", result.data)
                    refreshAppLogs()
                    enqueueEffect(
                        key = "home.appLogs.exported",
                        effect = HomeUiEffect.ShowMessage(
                            com.jasmine.core.ui.UiText.RawString("已导出到下载目录：${result.data}"),
                        ),
                    )
                }
                is AppResult.Failure -> enqueueEffect(
                    key = "home.appLogs.exportFailed",
                    effect = HomeUiEffect.ShowMessage(result.error.toHomeUiText()),
                )
            }
        }
    }

    /** 把崩溃记录合并导出到手机下载目录，结果用提示条告知文件名或失败原因。 */
    private fun exportCrashLogs() {
        if (crashExportJob?.isActive == true) return
        crashExportJob = viewModelScope.launch {
            when (val result = crashLogRepository.exportCrashes()) {
                is AppResult.Success -> enqueueEffect(
                    key = "home.crashLogs.exported",
                    effect = HomeUiEffect.ShowMessage(
                        com.jasmine.core.ui.UiText.RawString("已导出到下载目录：${result.data}"),
                    ),
                )
                is AppResult.Failure -> enqueueEffect(
                    key = "home.crashLogs.exportFailed",
                    effect = HomeUiEffect.ShowMessage(result.error.toHomeUiText()),
                )
            }
        }
    }

    fun onInstallHandled() {
        pendingInstall.value = null
        dispatch(HomeMutation.UpdateDownloadCancelled)
    }

    @MainThread
    private fun enqueueEffect(key: String, effect: HomeUiEffect) {
        val pending = PendingEffect(effectIds.getAndIncrement(), key, EffectKind.MESSAGE, effect)
        var outcome: EnqueueOutcome? = null
        writeState { state ->
            val decision = decideEffectEnqueue(state.pendingEffects, state.blockedActions, pending)
            outcome = decision.outcome
            state.copy(
                pendingEffects = decision.effects,
                blockedActions = decision.blockedActions,
                effectRecoveryRequired = decision.outcome == EnqueueOutcome.ACTION_BLOCKED ||
                    decision.outcome == EnqueueOutcome.ACTION_OVERFLOW,
            )
        }
        when (outcome) {
            EnqueueOutcome.MESSAGE_REJECTED ->
                logger.warn("Pending message rejected because the effect queue is full: $key")
            EnqueueOutcome.ACTION_BLOCKED, EnqueueOutcome.ACTION_OVERFLOW ->
                logger.error("Pending action blocked because the effect queue is full: $key")
            EnqueueOutcome.ENQUEUED, EnqueueOutcome.MERGED, null -> Unit
        }
    }

    private inline fun writeState(transform: (HomeUiState) -> HomeUiState) {
        _uiState.update(transform)
    }

    private fun dispatch(mutation: HomeMutation) {
        writeState { HomeReducer.reduce(it, mutation) }
    }
}
