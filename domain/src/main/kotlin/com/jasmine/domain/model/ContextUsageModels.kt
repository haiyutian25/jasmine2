package com.jasmine.domain.model

/**
 * 五类上下文用量（对应 Rust 还原的 `usageByCategory`，version=1）。
 *
 * 字段与 Rust 还原的 `usageByCategory` 一一对应（version=1）：
 * systemPrompt（系统提示词与 user 隐藏区）、tools（工具定义与工具调用记录/结果）、
 * mcp（MCP/连接器工具）、skills（Skill 技能片段）、conversation（对话消息与图片）。
 */
data class ChatUsageByCategory(
    val systemPrompt: Long = 0,
    val conversation: Long = 0,
    val tools: Long = 0,
    val mcp: Long = 0,
    val skills: Long = 0,
    val version: Int = 1,
) {
    val total: Long get() = systemPrompt + conversation + tools + mcp + skills
}

/** 某会话当前上下文用量快照（对应扩展 `toContextUsageSnapshot` / `getContextUsage`）。 */
data class ChatContextUsage(
    val conversationId: String,
    val lastTokens: Long,
    val contextSize: Long? = null,
    val usageByCategory: ChatUsageByCategory? = null,
    /** 压缩后到下一次服务商用量回报之间，显示运行时的估算。 */
    val isEstimated: Boolean = false,
)

enum class ChatCompactionPhase { STARTED, PROGRESS, RETRYING, COMPLETED, FAILED, CANCELLED }

enum class ChatCompactionReason { BUDGET, CONTEXT_LIMIT, POST_TURN, MANUAL }

/** 仅独立命令触发压缩。附带结构化输入的同名文字属于普通消息。 */
fun String.isCompactCommand(input: ChatContextInput = ChatContextInput()): Boolean =
    trim() == "/compact" && input.isEmpty

/** 未指定自动阈值时使用窗口的 90%。比例和 Token 数二选一，回合结束阈值为 0 表示关闭。 */
data class ChatCompactionSettings(
    val postTurnCompactThresholdPercent: Int = 0,
    val autoCompactThresholdPercent: Int? = null,
    val autoCompactTokenLimit: Long? = null,
    val compactPrompt: String? = null,
)

/**
 * 一次上下文压缩的状态快照。前后用量均包含待处理输入，压缩后的用量是估算值。
 * 消息数不含系统消息。仅压缩成功时提供 afterTokens 和 afterMessages。
 */
data class ChatCompaction(
    val id: Long,
    val phase: ChatCompactionPhase,
    val reason: ChatCompactionReason,
    val beforeTokens: Long,
    val afterTokens: Long? = null,
    val contextSize: Long? = null,
    val beforeMessages: Int = 0,
    val afterMessages: Int? = null,
    val summaryChars: Int = 0,
    /** 压缩完成时模型生成的摘要正文；进行中、失败、取消或重试前为 null。 */
    val summary: String? = null,
    val retries: Int = 0,
)

/**
 * 模型服务商配置（对应原型 model-config 的一个条目）。
 *
 * Rust `models.json` 持久化模型能力（id/name/url/apiKey/maxInputTokens/maxOutputTokens/
 * supportsToolCall/supportsImages/supportsReasoning/reasoning），协议与传输方式由 Android
 * 侧元数据保存并在发起会话时传入。
 */
data class ChatModelProfile(
    /** 模型 ID（等于请求里的 model 名，也是 Rust `CustomModel.id`）。 */
    val id: String = "",
    /** 服务商名称（Rust `CustomModel.name`）。 */
    val providerName: String = "",
    val baseUrl: String = "",
    val apiKey: String = "",
    /** 模型名（Rust `CustomModel.id`，用于列表展示与请求）。 */
    val model: String = "",
    /** 接口协议：openai / anthropic / gemini。 */
    val protocol: String = "openai",
    /** 传输协议：chat / responses（仅 OpenAI 显示）。 */
    val api: String = "chat",
    val supportsToolCall: Boolean = true,
    val supportsImages: Boolean = false,
    val supportsReasoning: Boolean = true,
    val onlyReasoning: Boolean = false,
    val maxInputTokens: Long? = null,
    val maxOutputTokens: Long? = null,
    val contextLengths: List<Long> = emptyList(),
    val defaultContextLength: Long? = null,
    val effortLevels: List<String> = emptyList(),
    val defaultEffort: String = "",
    val supportsAudio: Boolean? = null,
    val compaction: ChatCompactionSettings? = null,
) {
    /** 与 Rust 的 resolve_session_context_budget 保持一致。 */
    val effectiveContextSize: Long?
        get() {
            val lengths = contextLengths.filter { it > 0 && (maxInputTokens == null || it <= maxInputTokens) }
                .distinct().sorted()
            return if (lengths.size >= 2) {
                defaultContextLength?.takeIf { it in lengths } ?: lengths.first()
            } else {
                maxInputTokens?.takeIf { it > 0 }
            }
        }

    /** 列表展示名：服务商名-模型名（与原型一致）。 */
    val displayName: String
        get() = listOf(providerName.trim(), model.ifBlank { id }.trim())
            .filter { it.isNotEmpty() }
            .joinToString("-")
            .ifEmpty { id }

    /** 转成当前聊天会话使用的供应商配置。 */
    fun toProviderConfig(effort: String = defaultEffort): ChatProviderConfig = ChatProviderConfig(
        protocol = protocol.ifBlank { "openai" },
        api = api.ifBlank { "chat" },
        baseUrl = baseUrl,
        model = model.ifBlank { id },
        apiKey = apiKey,
        reasoningEffort = effort,
    )
}
