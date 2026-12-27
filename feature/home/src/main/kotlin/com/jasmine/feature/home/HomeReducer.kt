package com.jasmine.feature.home

import com.jasmine.core.ui.EnqueueOutcome
import com.jasmine.core.ui.recoverBlockedActions
import com.jasmine.domain.model.ChatDeltaKind
import com.jasmine.domain.model.ChatRole

internal object HomeReducer {
    fun reduce(state: HomeUiState, mutation: HomeMutation): HomeUiState = when (mutation) {
        is HomeMutation.ConfigLoaded -> state.copy(config = mutation.config)
        is HomeMutation.ConfigSaved -> state.copy(config = mutation.config)
        is HomeMutation.ModelProfilesLoaded -> state.copy(modelProfiles = mutation.profiles)
        is HomeMutation.ContextUsageUpdated -> state.copy(contextUsage = mutation.usage)
        is HomeMutation.ChatInputChanged -> state.copy(input = mutation.text)
        is HomeMutation.ChatAttachmentAdded -> state.copy(attachments = state.attachments + mutation.name)
        is HomeMutation.ChatAttachmentRemoved -> state.copy(
            attachments = state.attachments.filterIndexed { index, _ -> index != mutation.index },
        )
        is HomeMutation.ChatSendStarted -> state.copy(
            input = "",
            attachments = emptyList(),
            isSending = true,
            error = null,
            messages = state.messages +
                ChatMessageUi(id = mutation.userId, role = ChatRole.USER, content = mutation.text) +
                ChatMessageUi(id = mutation.assistantId, role = ChatRole.ASSISTANT, isStreaming = true),
        )
        is HomeMutation.ChatDeltaReceived -> updateMessage(state, mutation.id) { message ->
            when (mutation.kind) {
                ChatDeltaKind.TEXT -> message.copy(content = message.content + mutation.text)
                ChatDeltaKind.REASONING -> message.copy(reasoning = message.reasoning + mutation.text)
            }
        }
        is HomeMutation.ChatReasoningFinished -> updateMessage(state, mutation.id) {
            it.copy(reasoningSeconds = mutation.seconds)
        }
        is HomeMutation.ChatToolStarted -> updateMessage(state, mutation.id) { message ->
            message.copy(
                toolCards = message.toolCards + ChatToolCardUi(
                    title = "正在调用工具 · ${mutation.name}",
                    detail = mutation.arguments,
                    isRunning = true,
                ),
            )
        }
        is HomeMutation.ChatToolFinished -> updateMessage(state, mutation.id) { message ->
            val detail = buildString {
                append(mutation.output)
                if (mutation.truncated) append("\n（已截断）")
            }
            val finished = ChatToolCardUi(
                title = if (mutation.isError) "工具 · ${mutation.name}（失败）" else "工具 · ${mutation.name}",
                detail = detail,
                isRunning = false,
                isError = mutation.isError,
            )
            val runningIndex = message.toolCards
                .indexOfLast { it.isRunning && it.title.contains(mutation.name) }
                .takeIf { it >= 0 }
                ?: message.toolCards.indexOfLast { it.isRunning }
            val cards = if (runningIndex >= 0) {
                message.toolCards.mapIndexed { index, card -> if (index == runningIndex) finished else card }
            } else {
                message.toolCards + finished
            }
            message.copy(toolCards = cards)
        }
        is HomeMutation.ChatUiStateUpdated -> updateMessage(state, mutation.id) {
            it.copy(uiState = mutation.state)
        }
        is HomeMutation.ChatFailed -> updateMessage(state, mutation.id) {
            it.copy(error = mutation.message, isStreaming = false)
        }.copy(isSending = false)
        is HomeMutation.ChatCompleted -> updateMessage(state, mutation.id) {
            it.copy(isStreaming = false)
        }.copy(isSending = false)
        is HomeMutation.ChatCancelled -> updateMessage(state, mutation.id) { message ->
            message.copy(
                content = message.content.ifEmpty { "已停止生成" },
                isStreaming = false,
                toolCards = message.toolCards.map { card ->
                    if (card.isRunning) card.copy(isRunning = false, title = card.title + "（已停止）") else card
                },
            )
        }.copy(isSending = false)
        HomeMutation.ConversationCleared -> state.copy(
            messages = emptyList(),
            input = "",
            attachments = emptyList(),
            isSending = false,
            isLoadingConversation = false,
            contextUsage = null,
            error = null,
        )
        HomeMutation.ConversationLoading -> state.copy(
            messages = emptyList(),
            input = "",
            attachments = emptyList(),
            isSending = false,
            isLoadingConversation = true,
            contextUsage = null,
            error = null,
        )
        is HomeMutation.ConversationsLoaded -> state.copy(conversations = mutation.conversations)
        is HomeMutation.ConversationOpened -> state.copy(
            messages = mutation.messages,
            attachments = emptyList(),
            isSending = false,
            isLoadingConversation = false,
            contextUsage = null,
            error = null,
        )
        is HomeMutation.ConversationDeleted -> state.copy(
            conversations = state.conversations.filterNot { it.id == mutation.id },
        )
        is HomeMutation.NavigationStyleLoaded -> state.copy(navigationStyle = mutation.style)
        is HomeMutation.AppThemeLoaded -> state.copy(appTheme = mutation.theme)
        is HomeMutation.AppLanguageLoaded -> state.copy(appLanguage = mutation.language)
        HomeMutation.UpdateCheckStarted -> state.copy(updateCheck = UpdateCheckUi.Checking)
        is HomeMutation.UpdateCheckSucceeded -> state.copy(
            updateCheck = if (mutation.info.hasUpdate) {
                UpdateCheckUi.Available(mutation.info)
            } else {
                UpdateCheckUi.UpToDate
            },
        )
        is HomeMutation.UpdateCheckFailed -> state.copy(
            updateCheck = UpdateCheckUi.Failed(mutation.error),
        )
        HomeMutation.UpdateDownloadStarted -> state.copy(
            updateInstall = UpdateInstallUi.Downloading(0, null),
        )
        is HomeMutation.UpdateDownloadProgress -> state.copy(
            updateInstall = UpdateInstallUi.Downloading(
                mutation.downloadedBytes,
                mutation.totalBytes,
            ),
        )
        is HomeMutation.UpdateDownloadSucceeded -> state.copy(
            updateInstall = UpdateInstallUi.Ready(mutation.path),
        )
        is HomeMutation.UpdateDownloadFailed -> state.copy(
            updateInstall = UpdateInstallUi.Failed(mutation.error),
        )
        HomeMutation.UpdateDownloadCancelled -> state.copy(updateInstall = UpdateInstallUi.Idle)
        is HomeMutation.CrashReportsLoaded -> state.copy(crashReports = mutation.reports)
        is HomeMutation.AppLogsLoaded -> state.copy(
            appLogFiles = mutation.files,
            logEngineInfo = mutation.engineInfo,
        )
        HomeMutation.SettingsOpened -> state.copy(isSettingsOpen = true)
        HomeMutation.SettingsDismissed -> state.copy(isSettingsOpen = false)
        HomeMutation.ErrorCleared -> state.copy(error = null)
        is HomeMutation.EffectConsumed -> state.copy(
            pendingEffects = state.pendingEffects.filterNot { it.id == mutation.id },
        )
        HomeMutation.BlockedActionsRecovered -> {
            val decision = recoverBlockedActions(state.pendingEffects, state.blockedActions)
            state.copy(
                pendingEffects = decision.effects,
                blockedActions = decision.blockedActions,
                effectRecoveryRequired = decision.outcome == EnqueueOutcome.ACTION_BLOCKED,
            )
        }
    }

    private fun updateMessage(
        state: HomeUiState,
        id: Long,
        transform: (ChatMessageUi) -> ChatMessageUi,
    ): HomeUiState = state.copy(
        messages = state.messages.map { if (it.id == id) transform(it) else it },
    )
}
