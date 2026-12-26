package com.jasmine.data.agent

import android.content.Context
import com.jasmine.core.common.IoDispatcher
import com.jasmine.core.logger.Logger
import com.jasmine.domain.model.ChatConversation
import com.jasmine.domain.model.ChatConversationSummary
import com.jasmine.domain.model.ChatDeltaKind
import com.jasmine.domain.model.ChatProviderConfig
import com.jasmine.domain.model.ChatReasoningEffortOption
import com.jasmine.domain.model.ChatReasoningEffortTable
import com.jasmine.domain.model.ChatRole
import com.jasmine.domain.model.ChatStreamEvent
import com.jasmine.domain.model.ChatToolRecord
import com.jasmine.domain.model.ChatTurn
import com.jasmine.domain.repository.AgentChatRepository
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.channels.trySendBlocking
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.flowOn
import uniffi.agent_ffi.AgentFfiException
import uniffi.agent_ffi.AgentRuntime
import uniffi.agent_ffi.FfiConversation
import uniffi.agent_ffi.FfiConversationSummary
import uniffi.agent_ffi.FfiDeltaKind
import uniffi.agent_ffi.FfiMessage
import uniffi.agent_ffi.FfiRole
import uniffi.agent_ffi.FfiSessionListener
import uniffi.agent_ffi.FfiTurnMetrics
import uniffi.agent_ffi.SessionHandle
import uniffi.agent_ffi.SessionRequest
import java.util.concurrent.atomic.AtomicReference
import javax.inject.Inject
import javax.inject.Singleton

/**
 * Rust Agent 的 Android 实现：通过 UniFFI 绑定调用内嵌装配产物的 AgentRuntime，
 * 把流式增量、思考过程、工具状态与错误映射成领域层事件。
 *
 * 模型配置（协议/端点/模型名/密钥）持久化在本机 SharedPreferences，不进入装配产物。
 */
@Singleton
class AgentChatRepositoryImpl @Inject constructor(
    @ApplicationContext private val context: Context,
    @IoDispatcher private val ioDispatcher: CoroutineDispatcher,
    private val logger: Logger,
) : AgentChatRepository {
    private val prefs by lazy {
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    }
    private val runtime: Result<AgentRuntime> by lazy {
        runCatching { AgentRuntime(context.filesDir.absolutePath) }
    }
    private val activeHandle = AtomicReference<SessionHandle?>(null)

    override fun loadConfig(): ChatProviderConfig = ChatProviderConfig(
        protocol = prefs.getString(KEY_PROTOCOL, "openai").orEmpty().ifBlank { "openai" },
        baseUrl = prefs.getString(KEY_BASE_URL, "").orEmpty(),
        model = prefs.getString(KEY_MODEL, "").orEmpty(),
        apiKey = prefs.getString(KEY_API_KEY, "").orEmpty(),
        reasoningEffort = prefs.getString(KEY_REASONING_EFFORT, "").orEmpty(),
    )

    override fun saveConfig(config: ChatProviderConfig) {
        prefs.edit()
            .putString(KEY_PROTOCOL, config.protocol)
            .putString(KEY_BASE_URL, config.baseUrl)
            .putString(KEY_MODEL, config.model)
            .putString(KEY_API_KEY, config.apiKey)
            .putString(KEY_REASONING_EFFORT, config.reasoningEffort)
            .apply()
    }

    override fun stream(
        conversationId: String?,
        message: String,
        config: ChatProviderConfig,
    ): Flow<ChatStreamEvent> = callbackFlow {
        val agentRuntime = runtime.getOrElse { error ->
            logger.error("Agent runtime init failed", error)
            trySendBlocking(ChatStreamEvent.Failed("Agent 初始化失败：${error.message ?: error}"))
            close()
            return@callbackFlow
        }
        val listener = object : FfiSessionListener {
            override fun onDelta(kind: FfiDeltaKind, text: String) {
                trySendBlocking(
                    ChatStreamEvent.Delta(
                        kind = if (kind == FfiDeltaKind.REASONING) ChatDeltaKind.REASONING else ChatDeltaKind.TEXT,
                        text = text,
                    ),
                )
            }

            override fun onToolCall(name: String, arguments: String) {
                trySendBlocking(ChatStreamEvent.ToolCall(name, arguments))
            }

            override fun onToolResult(name: String, output: String, truncated: Boolean, isError: Boolean) {
                trySendBlocking(ChatStreamEvent.ToolResult(name, output.take(500), truncated, isError))
            }

            override fun onError(code: String, message: String) {
                trySendBlocking(ChatStreamEvent.Failed("$code：$message"))
            }

            override fun onFinished() {
                trySendBlocking(ChatStreamEvent.Completed)
                close()
            }

            override fun onTurnMetrics(metrics: FfiTurnMetrics) {
                logger.warn(
                    "Agent turn metrics: turnId=${metrics.turnId} success=${metrics.success} " +
                        "latencyMs=${metrics.latencyMs} firstTokenMs=${metrics.firstTokenMs ?: -1} " +
                        "promptTokens=${metrics.promptTokens} completionTokens=${metrics.completionTokens} " +
                        "cachedPromptTokens=${metrics.cachedPromptTokens} " +
                        "cacheWritePromptTokens=${metrics.cacheWritePromptTokens} " +
                        "reasoningTokens=${metrics.reasoningTokens} hasUsage=${metrics.hasUsage} " +
                        "retries=${metrics.retries} modelCalls=${metrics.modelCalls} " +
                        "toolCalls=${metrics.toolCalls}",
                )
            }

            override fun onRetry(attempt: UInt, delayMs: ULong, layer: String) {
                logger.warn(
                    "Agent retry: layer=$layer attempt=$attempt delayMs=$delayMs",
                )
            }
        }
        val request = SessionRequest(
            prompt = message,
            conversationId = conversationId?.trim()?.ifBlank { null },
            protocol = config.protocol.trim().ifBlank { null },
            baseUrl = config.baseUrl.trim(),
            apiKey = config.apiKey.trim(),
            model = config.model.trim(),
            reasoningEffort = config.reasoningEffort.trim().ifBlank { null },
        )
        val handle = try {
            agentRuntime.startSession(request, listener)
        } catch (error: AgentFfiException) {
            trySendBlocking(ChatStreamEvent.Failed(error.message ?: "会话启动失败"))
            close()
            return@callbackFlow
        } catch (error: Exception) {
            logger.error("Failed to start agent session", error)
            trySendBlocking(ChatStreamEvent.Failed(error.message ?: "会话启动失败"))
            close()
            return@callbackFlow
        }
        activeHandle.set(handle)
        trySendBlocking(ChatStreamEvent.ConversationStarted(handle.conversationId()))
        awaitClose {
            runCatching { handle.cancel() }
            activeHandle.compareAndSet(handle, null)
        }
    }.flowOn(ioDispatcher)

    override fun cancel() {
        activeHandle.getAndSet(null)?.let { handle -> runCatching { handle.cancel() } }
    }

    override fun listConversations(): List<ChatConversationSummary> {
        val agentRuntime = runtime.getOrNull() ?: return emptyList()
        return runCatching {
            agentRuntime.listConversations().map { summary ->
                summary.toDomain()
            }
        }.getOrElse { error ->
            logger.error("Failed to list conversations", error)
            emptyList()
        }
    }

    override fun createConversation(): ChatConversation? {
        val agentRuntime = runtime.getOrNull() ?: return null
        return runCatching {
            agentRuntime.createConversation().toDomain()
        }.getOrElse { error ->
            logger.error("Failed to create conversation", error)
            null
        }
    }

    override fun getConversation(id: String): ChatConversation? {
        val agentRuntime = runtime.getOrNull() ?: return null
        return runCatching {
            agentRuntime.getConversation(id)?.toDomain()
        }.getOrElse { error ->
            logger.error("Failed to load conversation $id", error)
            null
        }
    }

    override fun deleteConversation(id: String): Boolean {
        val agentRuntime = runtime.getOrNull() ?: return false
        return runCatching { agentRuntime.deleteConversation(id) }.getOrElse { error ->
            logger.error("Failed to delete conversation $id", error)
            false
        }
    }

    override fun reasoningEffortTable(
        protocol: String,
        baseUrl: String,
        model: String,
    ): ChatReasoningEffortTable {
        val agentRuntime = runtime.getOrNull()
            ?: return ChatReasoningEffortTable(provider = "generic", defaultValue = "", options = emptyList())
        return runCatching {
            val table = agentRuntime.reasoningEffortTable(
                protocol.trim().ifBlank { "openai" },
                baseUrl.trim(),
                model.trim(),
            )
            ChatReasoningEffortTable(
                provider = table.provider,
                defaultValue = table.defaultValue,
                options = table.options.map { ChatReasoningEffortOption(it.value, it.label) },
            )
        }.getOrElse { error ->
            logger.error("Failed to load reasoning effort table", error)
            ChatReasoningEffortTable(provider = "generic", defaultValue = "", options = emptyList())
        }
    }

    private fun FfiConversationSummary.toDomain(): ChatConversationSummary = ChatConversationSummary(
        id = id,
        title = title,
        updatedAt = updatedAtMs.toLong(),
        messageCount = messageCount.toInt(),
    )

    private fun FfiConversation.toDomain(): ChatConversation = ChatConversation(
        id = id,
        title = title,
        updatedAt = updatedAtMs.toLong(),
        messages = messages.toDisplayTurns(),
    )

    /**
     * 历史恢复展示：保留用户/助手正文，并把助手的 tool_calls 与其后的 tool 结果
     * 合并回同一助手消息的工具卡片中（与进行中会话的展示一致，对齐 codex 历史回放）。
     */
    private fun List<FfiMessage>.toDisplayTurns(): List<ChatTurn> {
        val outputsByCallId = mutableMapOf<String, String>()
        for (message in this) {
            if (message.role == FfiRole.TOOL) {
                message.toolCallId?.let { callId -> outputsByCallId[callId] = message.content }
            }
        }
        val turns = mutableListOf<ChatTurn>()
        for (message in this) {
            when (message.role) {
                FfiRole.USER -> turns += ChatTurn(ChatRole.USER, message.content)
                FfiRole.ASSISTANT -> {
                    val toolCalls = message.toolCalls.map { call ->
                        val rawOutput = outputsByCallId[call.id]
                        val output = rawOutput?.let(::stripToolIsolation)
                        ChatToolRecord(
                            name = call.name,
                            arguments = call.arguments,
                            output = output,
                            isError = output?.contains("\"ok\":false") == true,
                        )
                    }
                    if (message.content.isNotBlank() || toolCalls.isNotEmpty()) {
                        turns += ChatTurn(ChatRole.ASSISTANT, message.content, toolCalls)
                    }
                }
                FfiRole.TOOL -> Unit
            }
        }
        return turns
    }

    /** 工具结果在会话存储中以隔离标注包裹，展示时仅取回正文。 */
    private fun stripToolIsolation(content: String): String {
        val openMarker = "[tool_result untrusted=\"true\" source=\"tool:"
        if (!content.startsWith(openMarker)) return content
        val bodyStart = content.indexOf('\n')
        if (bodyStart < 0) return content
        val endMarker = "\n[/tool_result]"
        val body = content.substring(bodyStart + 1)
        return if (body.endsWith(endMarker)) body.dropLast(endMarker.length) else body
    }

    private companion object {
        const val PREFS_NAME = "agent_chat_config"
        const val KEY_PROTOCOL = "protocol"
        const val KEY_BASE_URL = "base_url"
        const val KEY_MODEL = "model"
        const val KEY_API_KEY = "api_key"
        const val KEY_REASONING_EFFORT = "reasoning_effort"
    }
}
