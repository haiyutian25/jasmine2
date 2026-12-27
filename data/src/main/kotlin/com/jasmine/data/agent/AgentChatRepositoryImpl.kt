package com.jasmine.data.agent

import android.content.Context
import com.jasmine.core.common.IoDispatcher
import com.jasmine.core.logger.Logger
import com.jasmine.domain.model.ChatContextUsage
import com.jasmine.domain.model.ChatConversation
import com.jasmine.domain.model.ChatConversationSummary
import com.jasmine.domain.model.ChatDeltaKind
import com.jasmine.domain.model.ChatModelProfile
import com.jasmine.domain.model.ChatProviderConfig
import com.jasmine.domain.model.ChatReasoningEffortOption
import com.jasmine.domain.model.ChatReasoningEffortTable
import com.jasmine.domain.model.ChatRole
import com.jasmine.domain.model.ChatStreamEvent
import com.jasmine.domain.model.ChatToolRecord
import com.jasmine.domain.model.ChatTurn
import com.jasmine.domain.model.ChatUsageByCategory
import com.jasmine.domain.repository.AgentChatRepository
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.channels.trySendBlocking
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import uniffi.agent_ffi.AgentFfiException
import uniffi.agent_ffi.AgentRuntime
import uniffi.agent_ffi.FfiContextUsageSnapshot
import uniffi.agent_ffi.FfiConversation
import uniffi.agent_ffi.FfiConversationSummary
import uniffi.agent_ffi.FfiDeltaKind
import uniffi.agent_ffi.FfiMessage
import uniffi.agent_ffi.FfiRole
import uniffi.agent_ffi.FfiUsageByCategory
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
        
        attempt { AgentRuntime(context.filesDir.absolutePath) }
    }

    private inline fun <T> attempt(block: () -> T): Result<T> =
        try {
            Result.success(block())
        } catch (error: CancellationException) {
            throw error
        } catch (error: Exception) {
            Result.failure(error)
        }
    private val activeHandle = AtomicReference<SessionHandle?>(null)
    private val sessionStart = Mutex()

    override fun loadConfig(): ChatProviderConfig = ChatProviderConfig(
        protocol = prefs.getString(KEY_PROTOCOL, "openai").orEmpty().ifBlank { "openai" },
        api = prefs.getString(KEY_API, "chat").orEmpty().ifBlank { "chat" },
        baseUrl = prefs.getString(KEY_BASE_URL, "").orEmpty(),
        model = prefs.getString(KEY_MODEL, "").orEmpty(),
        apiKey = prefs.getString(KEY_API_KEY, "").orEmpty(),
        reasoningEffort = prefs.getString(KEY_REASONING_EFFORT, "").orEmpty(),
    )

    override fun saveConfig(config: ChatProviderConfig) {
        prefs.edit()
            .putString(KEY_PROTOCOL, config.protocol)
            .putString(KEY_API, config.api)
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
        logger.info(
            "Start agent stream: conversation={}, protocol={}, model={}",
            conversationId ?: "new",
            config.protocol,
            config.model,
        )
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

            override fun onToolCall(callId: String, name: String, arguments: String) {
                trySendBlocking(ChatStreamEvent.ToolCall(callId, name, arguments))
            }

            override fun onToolResult(
                callId: String,
                name: String,
                output: String,
                truncated: Boolean,
                isError: Boolean,
            ) {
                trySendBlocking(
                    ChatStreamEvent.ToolResult(callId, name, output.take(500), truncated || output.length > 500, isError),
                )
            }

            override fun onError(code: String, message: String) {
                trySendBlocking(ChatStreamEvent.Failed("$code：$message"))
                // Rust 仍会通知 onFinished 释放资源，失败已经是本轮唯一的业务终态。
                close()
            }

            override fun onFinished() {
                trySendBlocking(ChatStreamEvent.Completed)
                close()
            }

            override fun onContextUsage(snapshot: FfiContextUsageSnapshot) {
                trySendBlocking(ChatStreamEvent.ContextUsage(snapshot.toDomain(resolveContextSize(loadConfig().model))))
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
                        "toolCalls=${metrics.toolCalls} toolRounds=${metrics.toolRounds} " +
                        "toolWaitMs=${metrics.toolWaitMs} rounds=${metrics.rounds}",
                )
            }

            override fun onRetry(attempt: UInt, delayMs: ULong, layer: String) {
                logger.warn(
                    "Agent retry: layer=$layer attempt=$attempt delayMs=$delayMs",
                )
            }
        }
        // 先发布会话 ID，再启动可能立即回调的原生任务。
        val id = conversationId?.trim()?.takeIf { it.isNotEmpty() } ?: agentRuntime.createConversation().id
        trySendBlocking(ChatStreamEvent.ConversationStarted(id))
        val request = SessionRequest(
            prompt = message,
            conversationId = id,
            protocol = config.protocol.trim().ifBlank { null },
            api = config.api.trim().ifBlank { null },
            baseUrl = config.baseUrl.trim(),
            apiKey = config.apiKey.trim(),
            model = config.model.trim(),
            reasoningEffort = config.reasoningEffort.trim().ifBlank { null },
        )
        val handle = try {
            // 上一次协程可能已被取消，但同步的 startSession 仍在执行。
            // 串行分配代次，防止旧启动覆盖较新的句柄。
            sessionStart.withLock {
                ensureActive()
                agentRuntime.startSession(request, listener).also { activeHandle.set(it) }
            }
        } catch (error: AgentFfiException) {
            trySendBlocking(ChatStreamEvent.Failed(error.message ?: "会话启动失败"))
            close()
            return@callbackFlow
        } catch (error: CancellationException) {
            throw error
        } catch (error: Exception) {
            logger.error("Failed to start agent session", error)
            trySendBlocking(ChatStreamEvent.Failed(error.message ?: "会话启动失败"))
            close()
            return@callbackFlow
        }
        awaitClose {
            attempt { handle.cancel() }
            activeHandle.compareAndSet(handle, null)
        }
    }.flowOn(ioDispatcher)

    override fun cancel() {
        activeHandle.getAndSet(null)?.let { handle -> attempt { handle.cancel() } }
    }

    override fun listConversations(): List<ChatConversationSummary> {
        val agentRuntime = runtime.getOrNull() ?: return emptyList()
        return attempt {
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
        return attempt {
            agentRuntime.createConversation().toDomain()
        }.getOrElse { error ->
            logger.error("Failed to create conversation", error)
            null
        }
    }

    override fun getConversation(id: String): ChatConversation? {
        val agentRuntime = runtime.getOrNull() ?: return null
        return attempt {
            agentRuntime.getConversation(id)?.toDomain()
        }.getOrElse { error ->
            logger.error("Failed to load conversation $id", error)
            null
        }
    }

    override fun deleteConversation(id: String): Boolean {
        val agentRuntime = runtime.getOrNull() ?: return false
        return attempt { agentRuntime.deleteConversation(id) }.getOrElse { error ->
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
        return attempt {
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

    override fun listModelProfiles(): List<ChatModelProfile> {
        val agentRuntime = runtime.getOrNull() ?: return emptyList()
        val result = attempt { agentRuntime.listLocalCustomModels() }.getOrElse { error ->
            logger.error("Failed to list local custom models", error)
            return emptyList()
        }
        val models = attempt { Json.parseToJsonElement(result.modelsJson).jsonArray }
            .getOrElse { error ->
                logger.error("Invalid local custom models json", error)
                return emptyList()
            }
        val meta = loadModelMeta()
        return models.mapNotNull { element ->
            val obj = attempt { element.jsonObject }.getOrNull() ?: return@mapNotNull null
            val id = obj.stringOrNull("id")?.takeIf { it.isNotBlank() } ?: return@mapNotNull null
            val reasoning = obj["reasoning"]?.let { attempt { it.jsonObject }.getOrNull() }
            val contextWindow = obj["contextWindow"]?.let { attempt { it.jsonObject }.getOrNull() }
            val supportedLengths = contextWindow?.get("supportedLengths")?.let { value ->
                attempt { value.jsonArray.mapNotNull { it.jsonPrimitive.longOrNull } }.getOrNull()
            }.orEmpty()
            val modelMeta = meta[id]
            ChatModelProfile(
                id = id,
                providerName = obj.stringOrNull("name").orEmpty(),
                baseUrl = obj.stringOrNull("url").orEmpty(),
                apiKey = obj.stringOrNull("apiKey").orEmpty(),
                model = id,
                protocol = modelMeta?.protocol ?: "openai",
                api = modelMeta?.api ?: "chat",
                supportsToolCall = obj.booleanOrNull("supportsToolCall") ?: true,
                supportsImages = obj.booleanOrNull("supportsImages") ?: false,
                supportsReasoning = obj.booleanOrNull("supportsReasoning") ?: false,
                onlyReasoning = obj.booleanOrNull("onlyReasoning") ?: false,
                maxInputTokens = obj.longOrNull("maxInputTokens"),
                maxOutputTokens = obj.longOrNull("maxOutputTokens"),
                contextLengths = supportedLengths,
                defaultContextLength = contextWindow?.longOrNull("defaultLength"),
                effortLevels = reasoning?.get("supportedEfforts")?.let { value ->
                    attempt {
                        value.jsonArray.mapNotNull { it.jsonPrimitive.contentOrNull }
                    }.getOrNull()
                }.orEmpty(),
                defaultEffort = reasoning?.stringOrNull("defaultEffort")
                    ?: reasoning?.stringOrNull("effort")
                    ?: "",
            )
        }
    }

    override fun saveModelProfile(
        profile: ChatModelProfile,
        previousId: String?,
    ): List<ChatModelProfile> {
        val agentRuntime = runtime.getOrNull() ?: return emptyList()
        val modelId = profile.model.trim().ifBlank { profile.id.trim() }
        val oldId = previousId?.trim()?.ifBlank { null }
        val defaultEffort = profile.defaultEffort.trim().let { value ->
            if (profile.effortLevels.isEmpty() || value in profile.effortLevels) value
            else profile.effortLevels.firstOrNull().orEmpty()
        }
        val payload = buildJsonObject {
            put("id", modelId)
            put("name", profile.providerName.trim())
            put("url", profile.baseUrl.trim())
            put("apiKey", profile.apiKey.trim())
            profile.maxInputTokens?.let { put("maxInputTokens", it) }
            profile.maxOutputTokens?.let { put("maxOutputTokens", it) }
            put("supportsToolCall", profile.supportsToolCall)
            put("supportsImages", profile.supportsImages)
            put("supportsReasoning", profile.supportsReasoning)
            if (profile.onlyReasoning) put("onlyReasoning", true)
            if (profile.supportsReasoning) {
                put(
                    "reasoning",
                    buildJsonObject {
                        put("defaultEffort", defaultEffort)
                        put(
                            "supportedEfforts",
                            buildJsonArray {
                                profile.effortLevels.forEach { add(JsonPrimitive(it)) }
                            },
                        )
                    },
                )
            }
            if (profile.contextLengths.isNotEmpty()) {
                put(
                    "contextWindow",
                    buildJsonObject {
                        put(
                            "supportedLengths",
                            buildJsonArray {
                                profile.contextLengths.forEach { add(JsonPrimitive(it)) }
                            },
                        )
                        profile.defaultContextLength?.let { put("defaultLength", it) }
                    },
                )
            }
        }
        attempt {
            agentRuntime.saveLocalCustomModel(payload.toString(), oldId, true)
        }.onFailure { error ->
            logger.error("Failed to save local custom model $modelId", error)
            return listModelProfiles()
        }
        val meta = loadModelMeta().toMutableMap()
        if (oldId != null && oldId != modelId) meta.remove(oldId)
        meta[modelId] = ModelMeta(profile.protocol.trim().ifBlank { "openai" }, profile.api.trim().ifBlank { "chat" })
        saveModelMeta(meta)

        // 当前激活的模型被新增（尚无激活模型）/编辑/改名时，同步激活配置。
        val current = loadConfig()
        if (current.model.isBlank() || current.model == oldId || current.model == modelId) {
            val effort = current.reasoningEffort.takeIf {
                it.isNotBlank() && (profile.effortLevels.isEmpty() || it in profile.effortLevels)
            } ?: defaultEffort
            saveConfig(profile.toProviderConfig(effort))
        }
        return listModelProfiles()
    }

    override fun deleteModelProfile(id: String): List<ChatModelProfile> {
        val agentRuntime = runtime.getOrNull() ?: return emptyList()
        attempt { agentRuntime.deleteLocalCustomModel(id) }.onFailure { error ->
            logger.error("Failed to delete local custom model $id", error)
        }
        val meta = loadModelMeta().toMutableMap()
        meta.remove(id)
        saveModelMeta(meta)
        val remaining = listModelProfiles()
        val current = loadConfig()
        if (current.model == id) {
            val replacement = remaining.firstOrNull()
            if (replacement != null) {
                saveConfig(replacement.toProviderConfig(replacement.defaultEffort))
            } else {
                saveConfig(ChatProviderConfig())
            }
        }
        return remaining
    }

    override fun getContextUsage(conversationId: String): ChatContextUsage? {
        val agentRuntime = runtime.getOrNull() ?: return null
        attempt { agentRuntime.getContextUsage(conversationId) }.getOrNull()?.let { snapshot ->
            return snapshot.toDomain(resolveContextSize(loadConfig().model))
        }
        val persisted = attempt {
            agentRuntime.getPersistedContextUsage(conversationId)
        }.getOrNull() ?: return null
        return ChatContextUsage(
            conversationId = conversationId,
            lastTokens = persisted.contextTokens,
            contextSize = resolveContextSize(loadConfig().model),
            usageByCategory = persisted.usageByCategory.toDomain(),
        )
    }

    override fun resetContextSize(conversationId: String): ChatContextUsage? {
        val agentRuntime = runtime.getOrNull() ?: return null
        return attempt { agentRuntime.resetContextSize(conversationId) }
            .getOrNull()
            ?.toDomain(resolveContextSize(loadConfig().model))
    }

    private fun resolveContextSize(modelId: String): Long? {
        if (modelId.isBlank()) return null
        return listModelProfiles().firstOrNull { it.model == modelId || it.id == modelId }?.let { profile ->
            val lengths = profile.contextLengths.filter { it > 0 && (profile.maxInputTokens == null || it <= profile.maxInputTokens!!) }
                .distinct()
                .sorted()
            when {
                lengths.size >= 2 -> profile.defaultContextLength?.takeIf { it in lengths } ?: lengths.first()
                else -> profile.maxInputTokens
            }
        }
    }

    private fun loadModelMeta(): Map<String, ModelMeta> {
        val raw = prefs.getString(KEY_MODEL_META, null) ?: return emptyMap()
        return attempt {
            Json.parseToJsonElement(raw).jsonObject.mapValues { (_, value) ->
                val obj = value.jsonObject
                ModelMeta(
                    protocol = obj.stringOrNull("protocol") ?: "openai",
                    api = obj.stringOrNull("api") ?: "chat",
                )
            }
        }.getOrElse { emptyMap() }
    }

    private fun saveModelMeta(meta: Map<String, ModelMeta>) {
        val encoded = buildJsonObject {
            meta.forEach { (id, value) ->
                put(
                    id,
                    buildJsonObject {
                        put("protocol", value.protocol)
                        put("api", value.api)
                    },
                )
            }
        }.toString()
        prefs.edit().putString(KEY_MODEL_META, encoded).apply()
    }

    private fun JsonObject.stringOrNull(key: String): String? =
        this[key]?.let { attempt { it.jsonPrimitive.contentOrNull }.getOrNull() }

    private fun JsonObject.longOrNull(key: String): Long? =
        this[key]?.let { attempt { it.jsonPrimitive.longOrNull }.getOrNull() }

    private fun JsonObject.booleanOrNull(key: String): Boolean? =
        this[key]?.let { attempt { it.jsonPrimitive.booleanOrNull }.getOrNull() }

    internal data class ModelMeta(val protocol: String, val api: String)

    private fun FfiUsageByCategory.toDomain(): ChatUsageByCategory = ChatUsageByCategory(
        systemPrompt = systemPrompt,
        conversation = conversation,
        tools = tools,
        mcp = mcp,
        skills = skills,
        version = version.toInt(),
    )

    private fun FfiContextUsageSnapshot.toDomain(fallbackSize: Long?): ChatContextUsage =
        ChatContextUsage(
            conversationId = conversationId,
            lastTokens = lastTokens,
            contextSize = contextSize ?: fallbackSize,
            usageByCategory = usageByCategory?.toDomain(),
        )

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
        val turns = mutableListOf<ChatTurn>()
        for ((index, message) in withIndex()) {
            when (message.role) {
                FfiRole.USER -> turns += ChatTurn(ChatRole.USER, message.content)
                FfiRole.ASSISTANT -> {
                    // ID 只在一个工具组内唯一。下一轮模型可能再次使用相同的 ID。
                    val outputsByCallId = mutableMapOf<String, String>()
                    var next = index + 1
                    while (next < size && this[next].role == FfiRole.TOOL) {
                        val result = this[next++]
                        result.toolCallId?.let { outputsByCallId[it] = result.content }
                    }
                    val toolCalls = message.toolCalls.map { call ->
                        val rawOutput = outputsByCallId[call.id]
                        val output = rawOutput?.let(::stripToolIsolation)
                        ChatToolRecord(
                            callId = call.id,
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
        const val KEY_API = "api"
        const val KEY_BASE_URL = "base_url"
        const val KEY_MODEL = "model"
        const val KEY_API_KEY = "api_key"
        const val KEY_REASONING_EFFORT = "reasoning_effort"
        const val KEY_MODEL_META = "model_meta"
    }
}
