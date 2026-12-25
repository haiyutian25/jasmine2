package com.jasmine.domain.model

/** 聊天消息的发送方。 */
enum class ChatRole { USER, ASSISTANT }

/** 流式增量的类型：正文或推理模型的思考内容。 */
enum class ChatDeltaKind { TEXT, REASONING }

/** 一轮对话内容，用于把历史交给模型。 */
data class ChatTurn(val role: ChatRole, val content: String)

/**
 * 模型供应商配置：协议、端点、模型名与密钥都由用户在聊天页配置，
 * 不写死在代码或装配产物里。
 */
data class ChatProviderConfig(
    val protocol: String = "openai",
    val baseUrl: String = "",
    val model: String = "",
    val apiKey: String = "",
)

/** Agent 流式对话事件。 */
sealed interface ChatStreamEvent {
    data class Delta(val kind: ChatDeltaKind, val text: String) : ChatStreamEvent
    data class ToolCall(val name: String, val arguments: String) : ChatStreamEvent
    data class ToolResult(
        val name: String,
        val output: String,
        val truncated: Boolean,
        val isError: Boolean,
    ) : ChatStreamEvent
    data class Failed(val message: String) : ChatStreamEvent
    data object Completed : ChatStreamEvent
}
