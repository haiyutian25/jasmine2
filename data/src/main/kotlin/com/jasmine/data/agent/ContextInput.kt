package com.jasmine.data.agent

import com.jasmine.domain.model.ChatCompactionSettings
import com.jasmine.domain.model.ChatContextInput
import com.jasmine.domain.model.ChatMedia
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import uniffi.agent_ffi.FfiLocalCustomModels

/** 对应 agent-ffi 的 ContextInput。聊天正文与宿主提供的元数据分开传递。 */
internal fun ChatContextInput.toContextJson(): String = buildJsonObject {
    put("pinInput", pinInput)
    put("media", media.toParts())
    put("context", buildJsonArray {
        for (entry in context) {
            add(buildJsonObject {
                put("kind", entry.kind.name.lowercase())
                put("content", entry.content)
                entry.key?.let { put("key", it) }
                entry.retainAcrossWindows?.let { put("retainAcrossWindows", it) }
                entry.retainInChildren?.let { put("retainInChildren", it) }
                put("pending", entry.pending)
                put("media", entry.media.toParts())
            })
        }
    })
}.toString()

private fun List<ChatMedia>.toParts(): JsonArray = buildJsonArray {
    for (part in this@toParts) {
        add(buildJsonObject {
            when (part) {
                is ChatMedia.Text -> {
                    put("type", "text")
                    put("text", part.text)
                }
                is ChatMedia.Image -> {
                    putSource("image", part.source)
                    part.detail?.let { put("detail", it) }
                    part.width?.let { put("width", it) }
                    part.height?.let { put("height", it) }
                }
                is ChatMedia.Audio -> {
                    putSource("audio", part.source)
                    part.durationMs?.let { put("duration_ms", it) }
                    part.transcript?.let { put("transcript", it) }
                }
            }
        })
    }
}

private fun JsonObjectBuilder.putSource(kind: String, source: ChatMedia.Source) {
    when (source) {
        is ChatMedia.Source.Url -> {
            put("type", kind)
            put("${kind}_url", source.url)
        }
        is ChatMedia.Source.File -> {
            put("type", "${kind}_file")
            put("file_id", source.id)
        }
    }
}

/** 沿用 Rust 的完整模型和可见性。传入空的可见性会让隐藏的模型重新出现。 */
internal fun FfiLocalCustomModels.updateCompaction(
    modelId: String,
    settings: ChatCompactionSettings,
    save: (String, Boolean) -> Unit,
): Boolean {
    val models = Json.parseToJsonElement(modelsJson).jsonArray
    val model = models.firstOrNull { it.jsonObject["id"] == JsonPrimitive(modelId) } ?: return false
    val updated = JsonObject(model.jsonObject + ("compaction" to settings.toSettingsJson()))
    save(updated.toString(), modelId in availableModels)
    return true
}

internal fun ChatCompactionSettings.toSettingsJson(): JsonObject = buildJsonObject {
    put("postTurnCompactThresholdPercent", postTurnCompactThresholdPercent)
    autoCompactThresholdPercent?.let { put("autoCompactThresholdPercent", it) }
    autoCompactTokenLimit?.let { put("autoCompactTokenLimit", it) }
    compactPrompt?.takeIf { it.isNotBlank() }?.let { put("compactPrompt", it) }
}

internal fun JsonObject.toCompactionSettings(): ChatCompactionSettings {
    fun field(name: String) = get(name) as? JsonPrimitive
    return ChatCompactionSettings(
        postTurnCompactThresholdPercent = field("postTurnCompactThresholdPercent")?.intOrNull ?: 0,
        autoCompactThresholdPercent = field("autoCompactThresholdPercent")?.intOrNull,
        autoCompactTokenLimit = field("autoCompactTokenLimit")?.longOrNull,
        compactPrompt = field("compactPrompt")?.contentOrNull?.takeIf { it.isNotBlank() },
    )
}
