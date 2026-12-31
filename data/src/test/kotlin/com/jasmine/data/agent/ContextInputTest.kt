package com.jasmine.data.agent

import com.jasmine.domain.model.ChatCompactionSettings
import com.jasmine.domain.model.ChatContextEntry
import com.jasmine.domain.model.ChatContextInput
import com.jasmine.domain.model.ChatContextKind
import com.jasmine.domain.model.ChatMedia
import com.jasmine.domain.model.isCompactCommand
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.agent_ffi.FfiLocalCustomModels

class ContextInputTest {
    @Test
    fun compactionUpdateKeepsModelFieldsAndVisibility() {
        val models = FfiLocalCustomModels(
            modelsJson = """[{"id":"shown"},{"id":"hidden","temperature":0.3,"compaction":{"compactPrompt":"old"}}]""",
            availableModels = listOf("shown"),
            path = "",
        )
        val settings = ChatCompactionSettings(autoCompactTokenLimit = 2000)
        assertTrue(models.updateCompaction("hidden", settings) { json, visible ->
            assertFalse(visible)
            val updated = Json.parseToJsonElement(json).jsonObject
            assertEquals("hidden", updated.getValue("id").jsonPrimitive.content)
            assertEquals("0.3", updated.getValue("temperature").jsonPrimitive.content)
            assertEquals(settings, updated.getValue("compaction").jsonObject.toCompactionSettings())
        })
        assertTrue(models.updateCompaction("shown", settings) { _, visible -> assertTrue(visible) })
        assertFalse(models.updateCompaction("missing", settings) { _, _ -> error("不可新增模型") })
    }

    @Test
    fun compactionLimitsAndMultilinePromptRoundTripIndependently() {
        val fixed = ChatCompactionSettings(autoCompactTokenLimit = 4_000_000_000L, compactPrompt = "保留约束\n列出待办")
        val percent = ChatCompactionSettings(autoCompactThresholdPercent = 72, postTurnCompactThresholdPercent = 85)
        for (settings in listOf(fixed, percent)) {
            assertEquals(settings, settings.toSettingsJson().toCompactionSettings())
        }
        val partial = Json.parseToJsonElement("""{"autoCompactThresholdPercent":70,"compactPrompt":" "}""")
        assertEquals(ChatCompactionSettings(autoCompactThresholdPercent = 70), partial.jsonObject.toCompactionSettings())
        assertFalse(fixed.copy(compactPrompt = "").toSettingsJson().containsKey("compactPrompt"))
    }

    @Test
    fun onlyStandaloneCommandsBypassInference() {
        assertTrue(" /compact\n".isCompactCommand())
        assertFalse("/compact now".isCompactCommand())
        assertFalse("/compact".isCompactCommand(ChatContextInput(pinInput = true)))
        assertFalse("/compact".isCompactCommand(ChatContextInput(media = listOf(ChatMedia.Text("note")))))
        val context = listOf(ChatContextEntry(ChatContextKind.DEVELOPER, "instructions"))
        assertFalse("/compact".isCompactCommand(ChatContextInput(context = context)))
    }

    @Test
    fun multipartEntriesPreserveOrderAndOptionalFlags() {
        val source = ChatMedia.Source.File("clip")
        val input = ChatContextInput(
            pinInput = true,
            media = listOf(
                ChatMedia.Image(ChatMedia.Source.Url("picture"), "original", 32, 64),
                ChatMedia.Text("正文"),
                ChatMedia.Audio(source, 123, "第一段"),
                ChatMedia.Audio(source, 456, "第二段"),
            ),
            context = listOf(
                ChatContextEntry(ChatContextKind.TOOL_OUTPUT, "result", "build", retainAcrossWindows = false),
                ChatContextEntry(ChatContextKind.AGENT, "mail", pending = true),
            ),
        )
        val obj = Json.parseToJsonElement(input.toContextJson()).jsonObject
        assertEquals("true", obj.getValue("pinInput").jsonPrimitive.content)
        val parts = obj.getValue("media").jsonArray.map { it.jsonObject }
        assertEquals(listOf("image", "text", "audio_file", "audio_file"), parts.map { it["type"]!!.jsonPrimitive.content })
        assertEquals("picture", parts.first().getValue("image_url").jsonPrimitive.content)
        assertEquals("456", parts.last().getValue("duration_ms").jsonPrimitive.content)
        assertEquals("第一段", parts[2].getValue("transcript").jsonPrimitive.content)
        val entries = obj.getValue("context").jsonArray.map { it.jsonObject }
        assertEquals("tool_output", entries.first().getValue("kind").jsonPrimitive.content)
        assertEquals("false", entries.first().getValue("retainAcrossWindows").jsonPrimitive.content)
        assertFalse(entries.last().containsKey("retainAcrossWindows"))
    }

    @Test
    fun modelSettingsRoundTripAndMissingFieldsKeepRuntimeDefaults() {
        val settings = ChatCompactionSettings(postTurnCompactThresholdPercent = 85)
        val encoded = settings.toSettingsJson()
        assertEquals(setOf("postTurnCompactThresholdPercent"), encoded.keys)
        assertEquals(settings, encoded.toCompactionSettings())
        assertEquals(ChatCompactionSettings(), JsonObject(emptyMap()).toCompactionSettings())
        val old = Json.parseToJsonElement(
            """{
                "tokenBudget": true,
                "retainClientDeveloperMessages": true,
                "retainClientToolOutputs": false,
                "postTurnCompactThresholdPercent": 85
            }""",
        )
        assertEquals(encoded, old.jsonObject.toCompactionSettings().toSettingsJson())
    }
}
