package com.jasmine.feature.home

import com.jasmine.domain.model.ChatContextUsage
import com.jasmine.domain.model.ChatDeltaKind
import com.jasmine.domain.model.ChatModelProfile
import com.jasmine.domain.model.ChatProviderConfig
import com.jasmine.domain.model.ChatRole
import com.jasmine.domain.model.CrashReport
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class HomeReducerTest {
    @Test
    fun sendAppendsUserAndStreamingAssistantMessages() {
        val state = HomeReducer.reduce(
            HomeUiState(input = "你好"),
            HomeMutation.ChatSendStarted(userId = 1, assistantId = 2, text = "你好"),
        )
        assertEquals("", state.input)
        assertTrue(state.isSending)
        assertEquals(2, state.messages.size)
        assertEquals(ChatRole.USER, state.messages[0].role)
        assertEquals("你好", state.messages[0].content)
        assertEquals(ChatRole.ASSISTANT, state.messages[1].role)
        assertTrue(state.messages[1].isStreaming)
    }

    @Test
    fun deltasAccumulateSeparatelyAndCompletionClearsSending() {
        var state = HomeReducer.reduce(
            HomeUiState(),
            HomeMutation.ChatSendStarted(userId = 1, assistantId = 2, text = "hi"),
        )
        state = HomeReducer.reduce(state, HomeMutation.ChatDeltaReceived(2, ChatDeltaKind.REASONING, "思考"))
        state = HomeReducer.reduce(state, HomeMutation.ChatDeltaReceived(2, ChatDeltaKind.TEXT, "回答"))
        state = HomeReducer.reduce(state, HomeMutation.ChatCompleted(2))
        val assistant = state.messages.last()
        assertEquals("思考", assistant.reasoning)
        assertEquals("回答", assistant.content)
        assertFalse(assistant.isStreaming)
        assertFalse(state.isSending)
    }

    @Test
    fun attachmentsAndToolCardsFollowEvents() {
        var state = HomeReducer.reduce(HomeUiState(), HomeMutation.ChatAttachmentAdded("照片"))
        assertEquals(listOf("照片"), state.attachments)
        state = HomeReducer.reduce(
            state,
            HomeMutation.ChatSendStarted(userId = 1, assistantId = 2, text = "你好"),
        )
        assertTrue(state.attachments.isEmpty())
        state = HomeReducer.reduce(state, HomeMutation.ChatToolStarted(2, "echo", "{}"))
        assertEquals(1, state.messages.last().toolCards.size)
        assertTrue(state.messages.last().toolCards.last().isRunning)
        state = HomeReducer.reduce(state, HomeMutation.ChatToolFinished(2, "echo", "ok", false, false))
        assertEquals("工具 · echo", state.messages.last().toolCards.last().title)
        assertFalse(state.messages.last().toolCards.last().isRunning)
    }

    @Test
    fun openUiStateIsKeptPerMessage() {
        var state = HomeReducer.reduce(
            HomeUiState(),
            HomeMutation.ChatSendStarted(userId = 1, assistantId = 2, text = "hi"),
        )
        state = HomeReducer.reduce(state, HomeMutation.ChatUiStateUpdated(2, "{\"\$step\":1}"))
        assertEquals("{\"\$step\":1}", state.messages.last().uiState)
    }

    @Test
    fun configSavedAndSettingsFollowUserIntent() {
        val saved = HomeReducer.reduce(
            HomeUiState(),
            HomeMutation.ConfigSaved(
                ChatProviderConfig(
                    protocol = "openai",
                    api = "responses",
                    baseUrl = "https://x",
                    model = "m",
                    apiKey = "k",
                ),
            ),
        )
        assertEquals("openai", saved.config.protocol)
        assertEquals("responses", saved.config.api)
        assertTrue(HomeReducer.reduce(HomeUiState(), HomeMutation.SettingsOpened).isSettingsOpen)
        assertFalse(HomeReducer.reduce(HomeUiState(isSettingsOpen = true), HomeMutation.SettingsDismissed).isSettingsOpen)
    }

    @Test
    fun conversationClearedStartsNewChat() {
        var state = HomeReducer.reduce(
            HomeUiState(input = "旧输入", attachments = listOf("照片")),
            HomeMutation.ChatSendStarted(userId = 1, assistantId = 2, text = "你好"),
        )
        state = HomeReducer.reduce(state, HomeMutation.ConversationCleared)
        assertTrue(state.messages.isEmpty())
        assertEquals("", state.input)
        assertTrue(state.attachments.isEmpty())
        assertFalse(state.isSending)
    }

    @Test
    fun modelProfilesAndContextUsageFollowMutations() {
        val profile = ChatModelProfile(id = "deepseek-flash", providerName = "DeepSeek", model = "deepseek-flash")
        var state = HomeReducer.reduce(HomeUiState(), HomeMutation.ModelProfilesLoaded(listOf(profile)))
        assertEquals(listOf(profile), state.modelProfiles)
        val usage = ChatContextUsage(conversationId = "c1", lastTokens = 64000, contextSize = 200000)
        state = HomeReducer.reduce(state, HomeMutation.ContextUsageUpdated(usage))
        assertEquals(usage, state.contextUsage)
        state = HomeReducer.reduce(state, HomeMutation.ConversationCleared)
        assertTrue(state.messages.isEmpty())
    }

    @Test
    fun crashReportsAreStoredFromMutation() {
        val report = CrashReport(
            id = "crash_1",
            occurredAt = 1_700_000_000_000,
            threadName = "main",
            exceptionType = "java.lang.IllegalStateException",
            message = "boom",
            stackTrace = "java.lang.IllegalStateException: boom",
            appVersion = "1.0",
            device = "Test Device",
        )
        val state = HomeReducer.reduce(HomeUiState(), HomeMutation.CrashReportsLoaded(listOf(report)))
        assertEquals(listOf(report), state.crashReports)
        val logFiles = listOf(
            com.jasmine.domain.model.AppLogFile(
                name = "jasmine_text_20261227_1.log",
                kind = com.jasmine.domain.model.AppLogKind.TEXT,
                sizeBytes = 128,
                modifiedAt = 1_700_000_000_000,
            ),
        )
        val withLogs = HomeReducer.reduce(
            HomeUiState(),
            HomeMutation.AppLogsLoaded(logFiles, "BqLog 2.8.5"),
        )
        assertEquals(logFiles, withLogs.appLogFiles)
        assertEquals("BqLog 2.8.5", withLogs.logEngineInfo)
    }

    @Test
    fun conversationLoadingClearsContentUntilOpened() {
        var state = HomeReducer.reduce(
            HomeUiState(input = "草稿", messages = listOf(ChatMessageUi(id = 1, role = ChatRole.USER, content = "旧"))),
            HomeMutation.ConversationLoading,
        )
        assertTrue(state.messages.isEmpty())
        assertTrue(state.isLoadingConversation)
        assertEquals("", state.input)

        state = HomeReducer.reduce(
            state,
            HomeMutation.ConversationOpened(
                id = "conv_1",
                messages = listOf(ChatMessageUi(id = 2, role = ChatRole.USER, content = "新")),
            ),
        )
        assertFalse(state.isLoadingConversation)
        assertEquals(1, state.messages.size)
    }
}
