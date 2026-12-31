package com.jasmine.feature.home

import com.jasmine.core.common.AppError
import com.jasmine.core.ui.EffectHandleFailure
import com.jasmine.core.ui.PendingEffect
import com.jasmine.core.ui.UiText
import com.jasmine.domain.model.AppLanguage
import com.jasmine.domain.model.AppLogFile
import com.jasmine.domain.model.AppTheme
import com.jasmine.domain.model.AppUpdateInfo
import com.jasmine.domain.model.ChatCompaction
import com.jasmine.domain.model.ChatCompactionPhase
import com.jasmine.domain.model.ChatCompactionSettings
import com.jasmine.domain.model.ChatCompactionReason
import com.jasmine.domain.model.ChatContextUsage
import com.jasmine.domain.model.ChatConversationSummary
import com.jasmine.domain.model.ChatModelProfile
import com.jasmine.domain.model.ChatPinChoice
import com.jasmine.domain.model.ChatProviderConfig
import com.jasmine.domain.model.ChatRole
import com.jasmine.domain.model.ChatToolRecord
import com.jasmine.domain.model.CrashReport
import com.jasmine.domain.model.NavigationStyle

internal enum class ToolStatus { RUNNING, SUCCEEDED, FAILED, CANCELLED, INCOMPLETE }

/** 调用参数和结果分开保留，时间线详情按工具类型读取原文。 */
internal data class ChatToolCardUi(
    val callId: String,
    val name: String,
    val arguments: String,
    val status: ToolStatus,
    val output: String? = null,
    val truncated: Boolean = false,
    val durationMs: Long? = null,
) {
    val isRunning: Boolean get() = status == ToolStatus.RUNNING
    val isError: Boolean get() = status == ToolStatus.FAILED || status == ToolStatus.INCOMPLETE
}

/** 空字符串是有效的工具结果，只有 null 表示历史中缺少结果。 */
internal fun toolResultStatus(output: String?, isError: Boolean): ToolStatus = when {
    isError -> ToolStatus.FAILED
    output == null -> ToolStatus.INCOMPLETE
    else -> ToolStatus.SUCCEEDED
}

internal fun ChatToolRecord.toToolCardUi(): ChatToolCardUi = ChatToolCardUi(
    callId = callId,
    name = name,
    arguments = arguments,
    status = toolResultStatus(output, isError),
    output = output,
    truncated = truncated,
)

/** 固定首次出现的位置，避免后续工具调用把压缩卡片挤到消息末尾。 */
internal data class ChatCompactionUi(
    val snapshot: ChatCompaction,
    val toolsBefore: Int,
    val durationMs: Long? = null,
) {
    val afterAnswer: Boolean get() = snapshot.reason == ChatCompactionReason.POST_TURN
    val isRunning: Boolean get() = when (snapshot.phase) {
        ChatCompactionPhase.STARTED, ChatCompactionPhase.PROGRESS, ChatCompactionPhase.RETRYING -> true
        ChatCompactionPhase.COMPLETED, ChatCompactionPhase.CANCELLED, ChatCompactionPhase.FAILED -> false
    }
}

/** 聊天消息在界面上的状态。 */
internal data class ChatMessageUi(
    val id: Long,
    val role: ChatRole,
    val content: String = "",
    /** 推理模型的思考过程；与正文分开显示。 */
    val reasoning: String = "",
    /** 思考完成后的耗时秒数。历史消息没有计时数据。 */
    val reasoningSeconds: Int? = null,
    /** 工具调用与结果卡片。 */
    val toolCards: List<ChatToolCardUi> = emptyList(),
    /** 上下文压缩状态卡片。 */
    val compactions: List<ChatCompactionUi> = emptyList(),
    /** 动态 UI（OpenUI Lang）渲染器保存的状态 JSON。 */
    val uiState: String? = null,
    val isStreaming: Boolean = false,
    val error: String? = null,
) {
    val isThinking: Boolean get() = isStreaming && reasoning.isNotBlank() && reasoningSeconds == null
}

internal data class PinPrompt(val id: Long, val manual: Boolean, val choices: List<ChatPinChoice>)
internal data class LinuxPrompt(val id: Long, val command: String, val purpose: String)

internal data class HomeUiState(
    val messages: List<ChatMessageUi> = emptyList(),
    val conversations: List<ChatConversationSummary> = emptyList(),
    val input: String = "",
    val attachments: List<String> = emptyList(),
    val isSending: Boolean = false,
    val pinPrompt: PinPrompt? = null,
    val linuxPrompt: LinuxPrompt? = null,
    /** 正在从历史记录加载某条会话，界面已切到聊天页并显示加载中。 */
    val isLoadingConversation: Boolean = false,
    val config: ChatProviderConfig = ChatProviderConfig(),
    /** Rust models.json 中保存的模型服务商列表。 */
    val modelProfiles: List<ChatModelProfile> = emptyList(),
    /** 当前会话的上下文用量快照（Rust 计算并推送）。 */
    val contextUsage: ChatContextUsage? = null,
    val isSettingsOpen: Boolean = false,
    val navigationStyle: NavigationStyle = NavigationStyle.SPRING,
    val appTheme: AppTheme = AppTheme.SYSTEM,
    val appLanguage: AppLanguage = AppLanguage.SYSTEM,
    /** 已安装版本名，检查更新页把它显示出来。 */
    val currentVersion: String = "",
    val updateCheck: UpdateCheckUi = UpdateCheckUi.Idle,
    val updateInstall: UpdateInstallUi = UpdateInstallUi.Idle,
    /** 自动采集到的崩溃记录，按时间倒序。 */
    val crashReports: List<CrashReport> = emptyList(),
    /** BqLog 落盘的运行日志文件，按修改时间倒序。 */
    val appLogFiles: List<AppLogFile> = emptyList(),
    /** 日志引擎信息（BqLog 版本与恢复能力）。 */
    val logEngineInfo: String = "",
    val error: AppError? = null,
    val pendingEffects: List<PendingEffect<HomeUiEffect>> = emptyList(),
    val blockedActions: List<PendingEffect<HomeUiEffect>> = emptyList(),
    val effectRecoveryRequired: Boolean = false,
)

/** 检查更新页的状态：查到的结果 + 下载安装的进度，两者独立。 */
internal sealed interface UpdateCheckUi {
    data object Idle : UpdateCheckUi
    data object Checking : UpdateCheckUi
    data object UpToDate : UpdateCheckUi
    data class Available(val info: AppUpdateInfo) : UpdateCheckUi
    data class Failed(val error: AppError) : UpdateCheckUi
}

/** 下载与安装的阶段，只在「发现新版本」之后有意义。 */
internal sealed interface UpdateInstallUi {
    data object Idle : UpdateInstallUi
    data class Downloading(val downloadedBytes: Long, val totalBytes: Long?) : UpdateInstallUi
    data class Ready(val path: String) : UpdateInstallUi
    data class Failed(val error: AppError) : UpdateInstallUi
}

internal val HomeUiState.activeProfile: ChatModelProfile?
    get() = modelProfiles.firstOrNull { it.model == config.model || it.id == config.model }

internal val ChatProviderConfig.isConfigured: Boolean
    get() = model.isNotBlank() && baseUrl.isNotBlank() && apiKey.isNotBlank()

internal val HomeUiState.canCompact: Boolean
    get() = !isSending && !isLoadingConversation && config.isConfigured &&
        messages.any { it.role == ChatRole.USER }

internal sealed interface HomeUiEvent {
    data class ChatInputChanged(val text: String) : HomeUiEvent
    data object SendMessage : HomeUiEvent
    data object CancelGeneration : HomeUiEvent
    data class ResolvePins(val promptId: Long, val selected: List<Long>?) : HomeUiEvent
    data class ResolveLinux(val promptId: Long, val allow: Boolean) : HomeUiEvent
    /** 清空当前对话，开启新会话。 */
    data object NewConversation : HomeUiEvent
    /** 打开一条历史会话。 */
    data class OpenConversation(val id: String) : HomeUiEvent
    /** 删除一条历史会话。 */
    data class DeleteConversation(val id: String) : HomeUiEvent
    data class AddAttachment(val name: String) : HomeUiEvent
    data class RemoveAttachment(val index: Int) : HomeUiEvent
    data class SaveConfig(val config: ChatProviderConfig) : HomeUiEvent
    data class SaveModelProfile(
        val profile: ChatModelProfile,
        val previousId: String? = null,
    ) : HomeUiEvent
    data class DeleteModelProfile(val id: String) : HomeUiEvent
    data class SaveCompactionSettings(val modelId: String, val settings: ChatCompactionSettings) : HomeUiEvent
    data class SelectModel(val profile: ChatModelProfile) : HomeUiEvent
    data class SelectReasoningEffort(val effort: String) : HomeUiEvent
    /** 动态 UI 动作（按钮/表单/@ToAssistant）触发的下一轮用户消息。 */
    data class SendPrompt(val text: String) : HomeUiEvent
    data class ChatUiStateChanged(val id: Long, val state: String) : HomeUiEvent
    data object OpenSettings : HomeUiEvent
    data object DismissSettings : HomeUiEvent
    data class SetNavigationStyle(val style: NavigationStyle) : HomeUiEvent
    data class SetAppTheme(val theme: AppTheme) : HomeUiEvent
    data class SetAppLanguage(val language: AppLanguage) : HomeUiEvent
    data object CheckForUpdate : HomeUiEvent
    data object DownloadUpdate : HomeUiEvent
    /** 取消正在进行的下载；半截文件由下载器一并删掉。 */
    data object CancelUpdateDownload : HomeUiEvent
    data class InstallUpdate(val path: String) : HomeUiEvent
    /** 把崩溃记录导出到手机下载目录。 */
    data object ExportCrashLogs : HomeUiEvent
    /** 刷新运行日志文件列表。 */
    data object RefreshAppLogs : HomeUiEvent
    /** 把运行日志解码合并后导出到手机下载目录。 */
    data object ExportAppLogs : HomeUiEvent
    data object DismissError : HomeUiEvent
    data object RecoverBlockedActions : HomeUiEvent
    data class EffectHandleFailed(val id: Long, val failure: EffectHandleFailure) : HomeUiEvent
    data class EffectConsumed(val id: Long) : HomeUiEvent
}

internal sealed interface HomeUiEffect {
    data class ShowMessage(val text: UiText) : HomeUiEffect
}
