package com.jasmine.data.agent

import android.content.Context
import com.jasmine.core.common.IoDispatcher
import com.jasmine.core.logger.Logger
import com.jasmine.domain.model.ChatDeltaKind
import com.jasmine.domain.model.ChatProviderConfig
import com.jasmine.domain.model.ChatRole
import com.jasmine.domain.model.ChatStreamEvent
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
    private val runtime: Result<AgentRuntime> by lazy { runCatching { AgentRuntime() } }
    private val activeHandle = AtomicReference<SessionHandle?>(null)

    override fun loadConfig(): ChatProviderConfig = ChatProviderConfig(
        protocol = prefs.getString(KEY_PROTOCOL, "openai").orEmpty().ifBlank { "openai" },
        baseUrl = prefs.getString(KEY_BASE_URL, "").orEmpty(),
        model = prefs.getString(KEY_MODEL, "").orEmpty(),
        apiKey = prefs.getString(KEY_API_KEY, "").orEmpty(),
    )

    override fun saveConfig(config: ChatProviderConfig) {
        prefs.edit()
            .putString(KEY_PROTOCOL, config.protocol)
            .putString(KEY_BASE_URL, config.baseUrl)
            .putString(KEY_MODEL, config.model)
            .putString(KEY_API_KEY, config.apiKey)
            .apply()
    }

    override fun stream(
        history: List<ChatTurn>,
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
            history = history.map { turn ->
                FfiMessage(
                    role = if (turn.role == ChatRole.USER) FfiRole.USER else FfiRole.ASSISTANT,
                    content = turn.content,
                    toolCalls = emptyList(),
                    toolCallId = null,
                )
            },
            protocol = config.protocol.trim().ifBlank { null },
            baseUrl = config.baseUrl.trim(),
            apiKey = config.apiKey.trim(),
            model = config.model.trim(),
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
        awaitClose {
            runCatching { handle.cancel() }
            activeHandle.compareAndSet(handle, null)
        }
    }.flowOn(ioDispatcher)

    override fun cancel() {
        activeHandle.getAndSet(null)?.let { handle -> runCatching { handle.cancel() } }
    }

    private companion object {
        const val PREFS_NAME = "agent_chat_config"
        const val KEY_PROTOCOL = "protocol"
        const val KEY_BASE_URL = "base_url"
        const val KEY_MODEL = "model"
        const val KEY_API_KEY = "api_key"
    }
}
