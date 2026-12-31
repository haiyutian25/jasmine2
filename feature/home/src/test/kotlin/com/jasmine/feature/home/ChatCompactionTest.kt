package com.jasmine.feature.home

import com.jasmine.domain.model.ChatCompaction
import com.jasmine.domain.model.ChatCompactionPhase
import com.jasmine.domain.model.ChatCompactionReason
import com.jasmine.domain.model.ChatContextUsage
import com.jasmine.domain.model.ChatDeltaKind
import com.jasmine.domain.model.ChatProviderConfig
import com.jasmine.domain.model.ChatRole
import com.jasmine.domain.model.ChatUsageByCategory
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ChatCompactionTest {
    private val started = ChatCompaction(
        id = 1,
        phase = ChatCompactionPhase.STARTED,
        reason = ChatCompactionReason.BUDGET,
        beforeTokens = 960,
        contextSize = 1000,
        beforeMessages = 8,
    )
    private val completed = started.copy(
        phase = ChatCompactionPhase.COMPLETED,
        summaryChars = 80,
        afterTokens = 140,
        afterMessages = 3,
    )
    private val usage = ChatContextUsage("a", 950, 1000, ChatUsageByCategory(conversation = 950))
    private val sending = HomeReducer.reduce(
        HomeUiState(contextUsage = usage),
        HomeMutation.ChatSendStarted(1, 2, "继续"),
    )

    private fun HomeUiState.receive(snapshot: ChatCompaction): HomeUiState =
        HomeReducer.reduce(this, HomeMutation.ChatCompactionUpdated(2, snapshot, "a"))

    @Test
    fun manualActionPreservesDraftAndAttachmentsAndDoesNotCreateACommandBubble() {
        val user = ChatMessageUi(1, ChatRole.USER, "已有消息")
        val draft = HomeUiState(
            config = ChatProviderConfig(model = "active", baseUrl = "https://example.invalid", apiKey = "fixture"),
            input = "待发送",
            attachments = listOf("照片"),
            messages = listOf(user),
        )
        assertTrue(draft.canCompact)
        assertFalse(draft.copy(config = ChatProviderConfig(model = "active")).canCompact)
        assertFalse(draft.copy(messages = emptyList()).canCompact)
        assertFalse(draft.copy(isLoadingConversation = true).canCompact)
        val started = HomeReducer.reduce(draft, HomeMutation.ChatSendStarted(2, 3, "/compact", SendSource.COMPONENT_ACTION))
        assertFalse(started.canCompact)
        assertEquals(draft.input, started.input)
        assertEquals(draft.attachments, started.attachments)
        assertEquals(listOf(user), started.messages.filter { it.role == ChatRole.USER })
    }

    @Test
    fun manualCompactionKeepsTheStatusCardWithoutAddingAUserPrompt() {
        val state = HomeReducer.reduce(HomeUiState(), HomeMutation.ChatSendStarted(1, 2, " /compact "))
            .receive(started.copy(reason = ChatCompactionReason.MANUAL))
            .receive(completed.copy(reason = ChatCompactionReason.MANUAL))
        val finished = HomeReducer.reduce(state, HomeMutation.ChatCompleted(2))
        val message = finished.messages.single()
        assertEquals(2L, message.id)
        assertEquals(ChatCompactionReason.MANUAL, message.compactions.single().snapshot.reason)
        assertTrue(message.content.isEmpty())
        assertFalse(finished.isSending)
    }

    @Test
    fun progressAndRetriesStayOnOneCardAndRealUsageReplacesEstimate() {
        val progress = started.copy(phase = ChatCompactionPhase.PROGRESS, summaryChars = 24)
        val retry = started.copy(phase = ChatCompactionPhase.RETRYING, retries = 1)
        var state = sending.receive(started).receive(progress).receive(retry)
        assertEquals(retry, state.messages.last().compactions.single().snapshot)
        assertEquals(usage, state.contextUsage)
        state = state.receive(completed)
        assertEquals(completed, state.messages.last().compactions.single().snapshot)
        assertEquals(state, state.receive(progress))
        assertTrue(state.messages.last().content.isEmpty())
        assertEquals(ChatContextUsage("a", 140, 1000, isEstimated = true), state.contextUsage)
        val reported = ChatContextUsage("a", 143, 1000, ChatUsageByCategory(conversation = 143))
        state = HomeReducer.reduce(state, HomeMutation.ContextUsageUpdated(reported))
        state = HomeReducer.reduce(state, HomeMutation.ChatDeltaReceived(2, ChatDeltaKind.TEXT, "回答"))
        state = HomeReducer.reduce(state, HomeMutation.ChatCompleted(2))
        assertEquals(reported, state.contextUsage)
        assertEquals("回答", state.messages.last().content)
        assertFalse(state.messages.last().compactions.single().isRunning)
    }

    @Test
    fun newCompactionKeepsItsPlaceAndCancellationRejectsLateEvents() {
        var state = sending.receive(completed)
        state = HomeReducer.reduce(state, HomeMutation.ChatToolStarted(2, "call", "echo", "{}"))
        state = HomeReducer.reduce(state, HomeMutation.ChatToolFinished(2, "call", "ok", false, false))
        state = state.receive(started.copy(id = 2))
        state = HomeReducer.reduce(state, HomeMutation.ChatCancelled(2))
        val cards = state.messages.last().compactions
        assertEquals(listOf(0, 1), cards.map { it.toolsBefore })
        assertEquals(completed, cards.first().snapshot)
        assertEquals(ChatCompactionPhase.CANCELLED, cards.last().snapshot.phase)
        assertTrue(state.messages.last().content.isEmpty())
        val next = HomeReducer.reduce(state, HomeMutation.ChatSendStarted(3, 4, "下一轮"))
        assertEquals(next, next.receive(completed.copy(id = 2)))
    }

    @Test
    fun failureAndClosedStreamsDoNotLeaveAnActiveCardOrChangeUsage() {
        for (end in listOf(HomeMutation.ChatFailed(2, "网络异常"), HomeMutation.ChatCompleted(2))) {
            val state = HomeReducer.reduce(sending.receive(started), end)
            assertEquals(ChatCompactionPhase.FAILED, state.messages.last().compactions.single().snapshot.phase)
            assertEquals(usage, state.contextUsage)
        }
        val postTurn = started.copy(reason = ChatCompactionReason.POST_TURN, phase = ChatCompactionPhase.FAILED)
        val answered = HomeReducer.reduce(sending, HomeMutation.ChatDeltaReceived(2, ChatDeltaKind.TEXT, "完成"))
        val state = HomeReducer.reduce(answered.receive(postTurn), HomeMutation.ChatCompleted(2))
        assertEquals("完成", state.messages.last().content)
        assertTrue(state.messages.last().compactions.single().afterAnswer)
        assertEquals(usage, state.contextUsage)
    }
}
