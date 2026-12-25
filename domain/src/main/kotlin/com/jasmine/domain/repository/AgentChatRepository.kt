package com.jasmine.domain.repository

import com.jasmine.domain.model.ChatProviderConfig
import com.jasmine.domain.model.ChatStreamEvent
import com.jasmine.domain.model.ChatTurn
import kotlinx.coroutines.flow.Flow

/**
 * Rust Agent 的聊天端口：数据层通过 UniFFI 接入编译期内嵌的装配产物，
 * 领域层与功能层只认识这个接口与流式事件。
 */
interface AgentChatRepository {
    /** 读取上次保存的模型供应商配置。 */
    fun loadConfig(): ChatProviderConfig

    /** 保存模型供应商配置。 */
    fun saveConfig(config: ChatProviderConfig)

    /**
     * 发送当前用户消息并流式返回回复。
     *
     * @param history 本轮之前已完成的对话历史（不含当前消息）。
     * @param message 当前用户输入。
     */
    fun stream(
        history: List<ChatTurn>,
        message: String,
        config: ChatProviderConfig,
    ): Flow<ChatStreamEvent>

    /** 取消正在进行的会话（原子取消标志，Rust 侧在循环/工具/网络边界检查）。 */
    fun cancel()
}
