package com.jasmine.data.agent

import com.jasmine.domain.model.ChatCompaction
import com.jasmine.domain.model.ChatCompactionPhase
import com.jasmine.domain.model.ChatCompactionReason
import uniffi.agent_ffi.FfiCompactionEvent
import uniffi.agent_ffi.FfiCompactionPhase
import uniffi.agent_ffi.FfiCompactionReason

/** 只将压缩状态和统计值传给聊天界面。 */
internal fun FfiCompactionEvent.toDomain(): ChatCompaction = ChatCompaction(
    id = id,
    phase = when (phase) {
        FfiCompactionPhase.STARTED -> ChatCompactionPhase.STARTED
        FfiCompactionPhase.PROGRESS -> ChatCompactionPhase.PROGRESS
        FfiCompactionPhase.RETRYING -> ChatCompactionPhase.RETRYING
        FfiCompactionPhase.COMPLETED -> ChatCompactionPhase.COMPLETED
        FfiCompactionPhase.FAILED -> ChatCompactionPhase.FAILED
        FfiCompactionPhase.CANCELLED -> ChatCompactionPhase.CANCELLED
    },
    reason = when (reason) {
        FfiCompactionReason.BUDGET -> ChatCompactionReason.BUDGET
        FfiCompactionReason.CONTEXT_LIMIT -> ChatCompactionReason.CONTEXT_LIMIT
        FfiCompactionReason.POST_TURN -> ChatCompactionReason.POST_TURN
        FfiCompactionReason.MANUAL -> ChatCompactionReason.MANUAL
    },
    beforeTokens = beforeTokens,
    afterTokens = afterTokens,
    contextSize = contextSize,
    beforeMessages = beforeMessages,
    afterMessages = afterMessages,
    summaryChars = summaryChars,
    summary = summary,
    retries = retries,
)
