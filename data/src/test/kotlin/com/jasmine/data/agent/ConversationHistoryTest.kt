package com.jasmine.data.agent

import com.jasmine.domain.model.ChatRole
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.agent_ffi.FfiMessage
import uniffi.agent_ffi.FfiRole
import uniffi.agent_ffi.FfiToolCall

class ConversationHistoryTest {
    private fun assistant(vararg ids: String, reasoning: String? = null) = FfiMessage(
        FfiRole.ASSISTANT, "", ids.map { FfiToolCall(it, "echo", "{}") }, null, null, null, reasoning,
    )

    private fun result(id: String, body: String, error: Boolean? = null, truncated: Boolean? = null) =
        FfiMessage(
            FfiRole.TOOL,
            "[tool_result untrusted=\"true\" source=\"tool:echo\"]\n$body\n[/tool_result]",
            emptyList(), id, error, truncated, null,
        )

    @Test
    fun metadataSurvivesHistoryAndIdsAreScopedToEachGroup() {
        val turns = listOf(
            assistant(reasoning = "之前的思考"),
            assistant("a", "b", reasoning = "工具选择"),
            result("b", """{"ok":false}""", error = false),
            result("a", "部分输出\n[工具输出超过 2 token 上限，已截断]", error = true, truncated = true),
            assistant("a", "b"),
            result("a", "第二组", error = false),
        ).toDisplayTurns()

        assertEquals(3, turns.size)
        assertEquals(ChatRole.ASSISTANT, turns.first().role)
        assertEquals("之前的思考", turns.first().reasoning)
        assertEquals("工具选择", turns[1].reasoning)
        val (a, b) = turns[1].toolCalls
        assertEquals("部分输出", a.output)
        assertTrue(a.isError && a.truncated)
        assertFalse(b.isError)
        assertEquals("第二组", turns[2].toolCalls.first().output)
        assertNull(turns[2].toolCalls.last().output)
    }

    @Test
    fun legacyResultsUseOnlyTheTopLevelFlagAndPreserveOrdinaryText() {
        val calls = listOf(
            assistant("a", "b", "c"),
            result("a", "{\"ok\": false}\n[工具输出超过 5 token 上限，已截断]"),
            result("b", """{"data":{"ok":false}}"""),
            result("c", "{未完成"),
        ).toDisplayTurns().single().toolCalls
        assertTrue(calls[0].isError && calls[0].truncated)
        assertFalse(calls[1].isError)
        assertFalse(calls[2].isError)
        assertEquals("{未完成", calls[2].output)
    }
}
