package com.jasmine.feature.home

import com.jasmine.core.ui.EnqueueOutcome
import com.jasmine.core.ui.recoverBlockedActions
import com.jasmine.domain.model.ChatCompactionPhase
import com.jasmine.domain.model.ChatContextUsage
import com.jasmine.domain.model.ChatDeltaKind
import com.jasmine.domain.model.ChatRole
import com.jasmine.domain.model.isCompactCommand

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
            pinPrompt = null,
            linuxPrompt = null,
            input = if (mutation.source == SendSource.COMPOSER) "" else state.input,
            attachments = if (mutation.source == SendSource.COMPOSER) emptyList() else state.attachments,
            isSending = true,
            error = null,
            messages = state.messages + buildList {
                if (!mutation.text.isCompactCommand()) {
                    add(ChatMessageUi(id = mutation.userId, role = ChatRole.USER, content = mutation.text))
                }
                add(ChatMessageUi(id = mutation.assistantId, role = ChatRole.ASSISTANT, isStreaming = true))
            },
        )
        is HomeMutation.ChatDeltaReceived -> updateMessage(state, mutation.id) { message ->
            when (mutation.kind) {
                ChatDeltaKind.TEXT -> message.copy(content = message.content + mutation.text)
                ChatDeltaKind.REASONING -> message.copy(
                    reasoning = message.reasoning + mutation.text,
                    reasoningSeconds = null,
                )
            }
        }
        is HomeMutation.ChatReasoningFinished -> updateMessage(state, mutation.id) {
            it.copy(reasoningSeconds = mutation.seconds)
        }
        is HomeMutation.ChatCompactionUpdated -> updateCompaction(state, mutation)
        is HomeMutation.PinPromptChanged -> if (state.isSending) state.copy(pinPrompt = mutation.prompt) else state
        is HomeMutation.LinuxPromptChanged -> if (state.isSending) state.copy(linuxPrompt = mutation.prompt) else state
        is HomeMutation.ChatToolStarted -> updateMessage(state, mutation.id) { message ->
            // 调用 ID 只在同一组内唯一，下一组可以复用已结束的 ID。
            if (!message.isStreaming || message.toolCards.any { it.isRunning && it.callId == mutation.callId }) {
                return@updateMessage message
            }
            message.copy(
                toolCards = message.toolCards + ChatToolCardUi(
                    callId = mutation.callId,
                    name = mutation.name,
                    arguments = mutation.arguments,
                    status = ToolStatus.RUNNING,
                ),
            )
        }
        is HomeMutation.ChatToolFinished -> updateMessage(state, mutation.id) { message ->
            message.copy(
                toolCards = message.toolCards.map { card ->
                    if (card.isRunning && card.callId == mutation.callId) {
                        card.copy(
                            status = toolResultStatus(mutation.output, mutation.isError),
                            output = mutation.output,
                            truncated = mutation.truncated,
                            durationMs = mutation.durationMs,
                        )
                    } else {
                        card
                    }
                },
            )
        }
        is HomeMutation.ChatUiStateUpdated -> updateMessage(state, mutation.id) {
            it.copy(uiState = mutation.state)
        }
        is HomeMutation.ChatFailed -> finish(state, mutation.id, ToolStatus.FAILED, mutation.message)
        is HomeMutation.ChatCompleted -> finish(state, mutation.id, ToolStatus.INCOMPLETE)
        is HomeMutation.ChatCancelled -> finish(state, mutation.id, ToolStatus.CANCELLED)
        HomeMutation.ConversationCleared -> state.copy(
            pinPrompt = null,
            linuxPrompt = null,
            messages = emptyList(),
            input = "",
            attachments = emptyList(),
            isSending = false,
            isLoadingConversation = false,
            contextUsage = null,
            error = null,
        )
        HomeMutation.ConversationLoading -> state.copy(
            pinPrompt = null,
            linuxPrompt = null,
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
            pinPrompt = null,
            linuxPrompt = null,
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

    private fun updateCompaction(
        state: HomeUiState,
        mutation: HomeMutation.ChatCompactionUpdated,
    ): HomeUiState {
        val message = state.messages.lastOrNull { it.id == mutation.id && it.isStreaming } ?: return state
        val event = mutation.snapshot
        val cards = message.compactions
        val index = cards.indexOfFirst { it.snapshot.id == event.id }
        val updated = if (index < 0) {
            cards + ChatCompactionUi(event, message.toolCards.size, mutation.durationMs)
        } else {
            if (!cards[index].isRunning) return state
            cards.toMutableList().apply {
                this[index] = cards[index].copy(
                    snapshot = event,
                    durationMs = mutation.durationMs ?: cards[index].durationMs,
                )
            }
        }
        val next = updateMessage(state, mutation.id) { it.copy(compactions = updated) }
        val after = event.afterTokens ?: return next
        val conversationId = mutation.conversationId ?: return next
        if (event.phase != ChatCompactionPhase.COMPLETED) return next
        // 原有分类属于压缩前的上下文。后续 ContextUsage 事件会整体替换估算。
        return next.copy(
            contextUsage = ChatContextUsage(conversationId, after, event.contextSize, isEstimated = true),
        )
    }

    private fun finish(
        state: HomeUiState,
        id: Long,
        unfinished: ToolStatus,
        error: String? = null,
    ): HomeUiState {
        // 重复或迟到的终态不得结束后续回合。
        if (state.messages.none { it.id == id && it.isStreaming }) return state
        return updateMessage(state, id) { message ->
            message.copy(
                error = error,
                content = if (
                    unfinished == ToolStatus.CANCELLED && message.content.isEmpty() &&
                    message.toolCards.none { it.isRunning } && message.compactions.none { it.isRunning }
                ) {
                    "已停止生成"
                } else {
                    message.content
                },
                isStreaming = false,
                toolCards = message.toolCards.map { card ->
                    if (card.isRunning) card.copy(status = unfinished) else card
                },
                compactions = message.compactions.map { card ->
                    if (!card.isRunning) return@map card
                    val phase = if (unfinished == ToolStatus.CANCELLED) {
                        ChatCompactionPhase.CANCELLED
                    } else {
                        ChatCompactionPhase.FAILED
                    }
                    card.copy(snapshot = card.snapshot.copy(phase = phase))
                },
            )
        }.copy(isSending = false, pinPrompt = null, linuxPrompt = null)
    }

    private fun updateMessage(
        state: HomeUiState,
        id: Long,
        transform: (ChatMessageUi) -> ChatMessageUi,
    ): HomeUiState = state.copy(
        messages = state.messages.map { if (it.id == id) transform(it) else it },
    )
}
