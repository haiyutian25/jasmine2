package com.jasmine.data.agent

import com.jasmine.domain.model.ChatRole
import com.jasmine.domain.model.ChatToolRecord
import com.jasmine.domain.model.ChatTurn
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import uniffi.agent_ffi.FfiMessage
import uniffi.agent_ffi.FfiRole
import uniffi.agent_ffi.FfiToolCall

/** 只在紧随助手消息的同一组结果中按 ID 配对，不跨组查找。 */
internal fun List<FfiMessage>.toDisplayTurns(): List<ChatTurn> {
    val turns = mutableListOf<ChatTurn>()
    var index = 0
    while (index < size) {
        val message = this[index++]
        when (message.role) {
            FfiRole.USER -> turns += ChatTurn(ChatRole.USER, message.content)
            FfiRole.ASSISTANT -> {
                val results = mutableMapOf<String, FfiMessage>()
                while (index < size && this[index].role == FfiRole.TOOL) {
                    val result = this[index++]
                    result.toolCallId?.let { results[it] = result }
                }
                val calls = message.toolCalls.map { it.toRecord(results[it.id]) }
                val reasoning = message.reasoningContent.orEmpty()
                if (message.content.isNotBlank() || reasoning.isNotBlank() || calls.isNotEmpty()) {
                    turns += ChatTurn(ChatRole.ASSISTANT, message.content, calls, reasoning)
                }
            }
            FfiRole.TOOL -> Unit
        }
    }
    return turns
}

private const val TOOL_OPEN = "[tool_result untrusted=\"true\" source=\"tool:"
private const val TOOL_CLOSE = "\n[/tool_result]"
private val truncationNotice = Regex("""\n\[工具输出超过 \d+ token 上限，已截断]$""")

private fun FfiToolCall.toRecord(result: FfiMessage?): ChatToolRecord {
    val raw = result?.content ?: return ChatToolRecord(id, name, arguments)
    val wrapped = raw.startsWith(TOOL_OPEN) && raw.endsWith(TOOL_CLOSE)
    val body = if (wrapped) raw.substringAfter('\n').removeSuffix(TOOL_CLOSE) else raw
    // 模型收到的截断说明只用于协议回传。界面根据标志统一显示一次。
    val notice = if (wrapped && result.toolTruncated != false) truncationNotice.find(body) else null
    val output = if (notice == null) body else body.take(notice.range.first)
    return ChatToolRecord(
        callId = id,
        name = name,
        arguments = arguments,
        output = output,
        isError = result.toolIsError ?: legacyToolError(output),
        truncated = result.toolTruncated ?: (notice != null),
    )
}

/** 旧版没有错误标志，仅识别最外层的布尔值，普通工具输出可以是任意文本。 */
private fun legacyToolError(output: String): Boolean {
    if (!output.trimStart().startsWith('{')) return false
    val value = try {
        Json.parseToJsonElement(output)
    } catch (ignored: SerializationException) {
        return false
    }
    return (value as? JsonObject)?.get("ok") == JsonPrimitive(false)
}
