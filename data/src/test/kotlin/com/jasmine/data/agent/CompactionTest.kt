package com.jasmine.data.agent

import com.jasmine.domain.model.ChatCompaction
import com.jasmine.domain.model.ChatCompactionPhase
import com.jasmine.domain.model.ChatCompactionReason
import org.junit.Assert.assertEquals
import org.junit.Test
import uniffi.agent_ffi.FfiCompactionEvent
import uniffi.agent_ffi.FfiCompactionPhase
import uniffi.agent_ffi.FfiCompactionReason
import uniffi.agent_ffi.FfiConverterTypeFfiCompactionEvent
import java.nio.ByteBuffer

class CompactionTest {
    @Test
    fun serializedCallbacksKeepTheIdCountsAndOptionalValues() {
        for (phase in FfiCompactionPhase.entries) {
            val complete = phase == FfiCompactionPhase.COMPLETED
            val event = FfiCompactionEvent(
                id = 2,
                phase = phase,
                reason = FfiCompactionReason.CONTEXT_LIMIT,
                beforeTokens = 128_096,
                afterTokens = if (complete) 5200 else null,
                contextSize = null,
                beforeMessages = 82,
                afterMessages = if (complete) 14 else null,
                summaryChars = 138,
                summary = if (complete) "对话摘要正文" else null,
                retries = 1,
            )
            val codec = FfiConverterTypeFfiCompactionEvent
            val bytes = ByteBuffer.allocate(codec.allocationSize(event).toInt())
            codec.write(event, bytes)
            bytes.flip()
            val actual = codec.read(bytes).toDomain()
            assertEquals(
                ChatCompaction(
                    id = 2,
                    phase = ChatCompactionPhase.valueOf(phase.name),
                    reason = ChatCompactionReason.CONTEXT_LIMIT,
                    beforeTokens = 128_096,
                    afterTokens = event.afterTokens,
                    beforeMessages = 82,
                    afterMessages = event.afterMessages,
                    summaryChars = 138,
                    summary = if (complete) "对话摘要正文" else null,
                    retries = 1,
                ),
                actual,
            )
        }
    }
}
