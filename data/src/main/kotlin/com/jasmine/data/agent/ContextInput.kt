package com.jasmine.data.agent

import com.jasmine.domain.model.ChatCompactionSettings
import com.jasmine.domain.model.ChatContextInput
import com.jasmine.domain.model.ChatMedia
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.put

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

internal fun ChatCompactionSettings.toSettingsJson(): JsonObject = buildJsonObject {
    put("tokenBudget", tokenBudget)
    put("retainClientDeveloperMessages", retainClientDeveloperMessages)
    put("retainClientToolOutputs", retainClientToolOutputs)
    put("postTurnCompactThresholdPercent", postTurnCompactThresholdPercent)
}

internal fun JsonObject.toCompactionSettings(): ChatCompactionSettings {
    fun field(name: String) = get(name) as? JsonPrimitive
    val defaults = ChatCompactionSettings()
    return ChatCompactionSettings(
        tokenBudget = field("tokenBudget")?.booleanOrNull ?: defaults.tokenBudget,
        retainClientDeveloperMessages = field("retainClientDeveloperMessages")?.booleanOrNull
            ?: defaults.retainClientDeveloperMessages,
        retainClientToolOutputs = field("retainClientToolOutputs")?.booleanOrNull ?: defaults.retainClientToolOutputs,
        postTurnCompactThresholdPercent = field("postTurnCompactThresholdPercent")?.intOrNull
            ?: defaults.postTurnCompactThresholdPercent,
    )
}
