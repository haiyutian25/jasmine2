package com.jasmine.domain.repository

import com.jasmine.domain.model.ChatCompactionSettings
import com.jasmine.domain.model.ChatContextInput
import com.jasmine.domain.model.ChatContextUsage
import com.jasmine.domain.model.ChatConversation
import com.jasmine.domain.model.ChatConversationSummary
import com.jasmine.domain.model.ChatModelProfile
import com.jasmine.domain.model.ChatProviderConfig
import com.jasmine.domain.model.ChatReasoningEffortTable
import com.jasmine.domain.model.ChatStreamEvent
import kotlinx.coroutines.flow.Flow

/**
 * Rust Agent 的聊天端口：数据层通过 UniFFI 接入编译期内嵌的装配产物，
 * 领域层与功能层只认识这个接口与流式事件。
 *
 * 历史会话的新建、保存、列表、恢复与删除均由 Rust 侧实现，Android 只负责展示与触发操作。
 */
interface AgentChatRepository {
    /** 读取上次保存的模型供应商配置。 */
    fun loadConfig(): ChatProviderConfig

    /** 保存模型供应商配置。 */
    fun saveConfig(config: ChatProviderConfig)

    /**
     * 发送当前用户消息并流式返回回复。
     *
     * @param conversationId 会话 ID；为空时由 Rust 新建会话并通过
     *   [ChatStreamEvent.ConversationStarted] 回传新 ID。
     * @param message 当前用户输入。
     * @param input 可选的宿主附件、固定选项及特殊上下文，独立于可见正文。
     */
    fun stream(
        conversationId: String?,
        message: String,
        config: ChatProviderConfig,
        input: ChatContextInput = ChatContextInput(),
    ): Flow<ChatStreamEvent>

    /** 读取 Rust 侧保存的历史会话列表。 */
    fun listConversations(): List<ChatConversationSummary>

    /** 预分配空会话，首条消息提交时才落盘。 */
    fun createConversation(): ChatConversation?

    /** 读取某个历史会话的消息（供恢复显示）。 */
    fun getConversation(id: String): ChatConversation?

    /** 删除某个历史会话。 */
    fun deleteConversation(id: String): Boolean

    /** 查询当前协议/端点/模型对应的思考强度档位表（选择项由 Rust 侧维护）。 */
    fun reasoningEffortTable(
        protocol: String,
        baseUrl: String,
        model: String,
    ): ChatReasoningEffortTable

    /** 取消正在进行的会话（原子取消标志，Rust 侧在循环/工具/网络边界检查）。 */
    fun cancel()

    /** 列出 Rust 侧 models.json 中的模型服务商配置。 */
    fun listModelProfiles(): List<ChatModelProfile>

    /** 新增或编辑模型服务商；[previousId] 非空表示重命名前的模型 ID。 */
    fun saveModelProfile(profile: ChatModelProfile, previousId: String? = null): List<ChatModelProfile>

    /** 仅更新已有模型的摘要设置，不切换模型。 */
    fun saveCompactionSettings(modelId: String, settings: ChatCompactionSettings): Boolean

    /** 删除一个模型服务商配置。 */
    fun deleteModelProfile(id: String): List<ChatModelProfile>

    /** 读取某会话当前上下文用量快照；无缓存时回退到持久化的 context-usage 事实。 */
    fun getContextUsage(conversationId: String): ChatContextUsage?

    /** 上下文窗口变化时清除缓存中的 contextSize，并返回剩余快照。 */
    fun resetContextSize(conversationId: String): ChatContextUsage?
}
