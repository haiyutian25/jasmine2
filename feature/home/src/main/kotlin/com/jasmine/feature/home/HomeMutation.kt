package com.jasmine.feature.home

import com.jasmine.core.common.AppError
import com.jasmine.domain.model.AppLanguage
import com.jasmine.domain.model.AppLogFile
import com.jasmine.domain.model.AppTheme
import com.jasmine.domain.model.AppUpdateInfo
import com.jasmine.domain.model.ChatCompaction
import com.jasmine.domain.model.ChatContextUsage
import com.jasmine.domain.model.ChatConversationSummary
import com.jasmine.domain.model.ChatDeltaKind
import com.jasmine.domain.model.ChatModelProfile
import com.jasmine.domain.model.ChatProviderConfig
import com.jasmine.domain.model.CrashReport
import com.jasmine.domain.model.NavigationStyle

internal enum class SendSource { COMPOSER, COMPONENT_ACTION }

internal sealed interface HomeMutation {
    data class ConfigLoaded(val config: ChatProviderConfig) : HomeMutation
    data class ConfigSaved(val config: ChatProviderConfig) : HomeMutation
    data class ModelProfilesLoaded(val profiles: List<ChatModelProfile>) : HomeMutation
    data class ContextUsageUpdated(val usage: ChatContextUsage?) : HomeMutation
    data class ChatInputChanged(val text: String) : HomeMutation
    data class ChatAttachmentAdded(val name: String) : HomeMutation
    data class ChatAttachmentRemoved(val index: Int) : HomeMutation
    data class ChatSendStarted(
        val userId: Long,
        val assistantId: Long,
        val text: String,
        val source: SendSource = SendSource.COMPOSER,
    ) : HomeMutation
    data class ChatDeltaReceived(val id: Long, val kind: ChatDeltaKind, val text: String) : HomeMutation
    data class ChatReasoningFinished(val id: Long, val seconds: Int) : HomeMutation
    data class PinPromptChanged(val prompt: PinPrompt?) : HomeMutation
    data class LinuxPromptChanged(val prompt: LinuxPrompt?) : HomeMutation
    data class ChatCompactionUpdated(
        val id: Long,
        val snapshot: ChatCompaction,
        val conversationId: String?,
        val durationMs: Long? = null,
    ) : HomeMutation
    data class ChatToolStarted(val id: Long, val callId: String, val name: String, val arguments: String) : HomeMutation
    data class ChatToolFinished(
        val id: Long,
        val callId: String,
        val output: String,
        val truncated: Boolean,
        val isError: Boolean,
        val durationMs: Long? = null,
    ) : HomeMutation
    data class ChatUiStateUpdated(val id: Long, val state: String) : HomeMutation
    data class ChatFailed(val id: Long, val message: String) : HomeMutation
    data class ChatCompleted(val id: Long) : HomeMutation
    data class ChatCancelled(val id: Long) : HomeMutation
    data object ConversationCleared : HomeMutation
    /** 先切到聊天页并显示加载中，历史会话内容稍后异步填充。 */
    data object ConversationLoading : HomeMutation
    data class ConversationsLoaded(val conversations: List<ChatConversationSummary>) : HomeMutation
    data class ConversationOpened(val id: String, val messages: List<ChatMessageUi>) : HomeMutation
    data class ConversationDeleted(val id: String) : HomeMutation
    data class NavigationStyleLoaded(val style: NavigationStyle) : HomeMutation
    data class AppThemeLoaded(val theme: AppTheme) : HomeMutation
    data class AppLanguageLoaded(val language: AppLanguage) : HomeMutation
    data object UpdateCheckStarted : HomeMutation
    data class UpdateCheckSucceeded(val info: AppUpdateInfo) : HomeMutation
    data class UpdateCheckFailed(val error: AppError) : HomeMutation
    data object UpdateDownloadStarted : HomeMutation
    data class UpdateDownloadProgress(
        val downloadedBytes: Long,
        val totalBytes: Long?,
    ) : HomeMutation
    data class UpdateDownloadSucceeded(val path: String) : HomeMutation
    data class UpdateDownloadFailed(val error: AppError) : HomeMutation
    data object UpdateDownloadCancelled : HomeMutation
    data class CrashReportsLoaded(val reports: List<CrashReport>) : HomeMutation
    data class AppLogsLoaded(
        val files: List<AppLogFile>,
        val engineInfo: String,
    ) : HomeMutation
    data object SettingsOpened : HomeMutation
    data object SettingsDismissed : HomeMutation
    data object ErrorCleared : HomeMutation
    data class EffectConsumed(val id: Long) : HomeMutation
    data object BlockedActionsRecovered : HomeMutation
}
