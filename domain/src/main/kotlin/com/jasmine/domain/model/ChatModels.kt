package com.jasmine.domain.model

/** 聊天消息的发送方。 */
enum class ChatRole { USER, ASSISTANT }

/** 流式增量的类型：正文或推理模型的思考内容。 */
enum class ChatDeltaKind { TEXT, REASONING }

/** 历史会话中一次工具调用及结果的展示记录。 */
data class ChatToolRecord(
    val callId: String,
    val name: String,
    val arguments: String,
    val output: String? = null,
    val isError: Boolean = false,
    val truncated: Boolean = false,
)

/** 一轮对话内容（含助手工具调用记录，用于展示与恢复）。 */
data class ChatTurn(
    val role: ChatRole,
    val content: String,
    val toolCalls: List<ChatToolRecord> = emptyList(),
    val reasoning: String = "",
)

/** 历史会话摘要（由 Rust 会话存储提供，侧边栏列表展示）。 */
data class ChatConversationSummary(
    val id: String,
    val title: String,
    val updatedAt: Long,
    val messageCount: Int,
)

/** 从 Rust 会话存储恢复的历史对话。 */
data class ChatConversation(
    val id: String,
    val title: String,
    val updatedAt: Long,
    val messages: List<ChatTurn>,
)

/**
 * 模型供应商配置：协议、端点、模型名与密钥都由用户在聊天页配置，
 * 不写死在代码或装配产物里。
 */
data class ChatProviderConfig(
    val protocol: String = "openai",
    /** OpenAI 端点：`chat`（Chat Completions，缺省）或 `responses`（Responses API）。 */
    val api: String = "chat",
    val baseUrl: String = "",
    val model: String = "",
    val apiKey: String = "",
    /** 思考强度档位值（由 Rust 档位表给出，例如 DeepSeek 的 none/low/high/max）；空表示不指定。 */
    val reasoningEffort: String = "",
)

/** 思考强度选项（档位表由 Rust 按供应商/协议维护）。 */
data class ChatReasoningEffortOption(
    val value: String,
    val label: String,
)

/** 当前供应商/协议对应的思考强度档位表。 */
data class ChatReasoningEffortTable(
    val provider: String,
    val defaultValue: String,
    val options: List<ChatReasoningEffortOption>,
)

/** id 仅标识本次压缩中的一条消息，允许正文相同的消息独立选择。 */
data class ChatPinChoice(val id: Long, val role: ChatRole, val text: String, val pinned: Boolean)

/** Agent 流式对话事件。 */
sealed interface ChatStreamEvent {
    class LinuxRequest(val command: String, val purpose: String, val respond: (Boolean) -> Unit) : ChatStreamEvent

    /** null 跳过并保留原状，空列表表示用户确认取消所有可选消息的固定。 */
    class PinRequest(
        val manual: Boolean,
        val choices: List<ChatPinChoice>,
        val respond: (List<Long>?) -> Unit,
    ) : ChatStreamEvent
    data class Delta(val kind: ChatDeltaKind, val text: String) : ChatStreamEvent
    data class ToolCall(val callId: String, val name: String, val arguments: String) : ChatStreamEvent
    data class ToolResult(
        val callId: String,
        val name: String,
        val output: String,
        val truncated: Boolean,
        val isError: Boolean,
    ) : ChatStreamEvent
    data class Failed(val message: String) : ChatStreamEvent
    /** 会话所属的会话 ID（新建会话时由 Rust 生成并回传）。 */
    data class ConversationStarted(val id: String) : ChatStreamEvent
    /** 回合结束后的上下文用量快照（Rust 计算并推送）。 */
    data class ContextUsage(val usage: ChatContextUsage) : ChatStreamEvent
    /** 同一回合可多次压缩，每次按 compaction.id 更新。 */
    data class Compaction(val compaction: ChatCompaction) : ChatStreamEvent
    data object Completed : ChatStreamEvent
}
