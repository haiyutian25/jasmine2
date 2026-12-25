package com.jasmine.core.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PendingEffectTest {
    @Test
    fun actionsJumpBeforeSuspendedMessages() {
        val message = PendingEffect(1, "message", EffectKind.MESSAGE, "m")
        val action = PendingEffect(2, "action", EffectKind.ACTION, "a")
        val decision = decideEffectEnqueue(listOf(message), emptyList(), action)
        assertEquals(listOf(action, message), decision.effects)
        assertEquals(EnqueueOutcome.ENQUEUED, decision.outcome)
    }

    @Test
    fun sameKindAndKeyMergesAcrossMainAndBlockedQueues() {
        val action = PendingEffect(1, "target", EffectKind.ACTION, "a")
        val duplicate = PendingEffect(2, "target", EffectKind.ACTION, "a")
        assertEquals(
            EnqueueOutcome.MERGED,
            decideEffectEnqueue(listOf(action), emptyList(), duplicate).outcome,
        )
        assertEquals(
            EnqueueOutcome.MERGED,
            decideEffectEnqueue(emptyList(), listOf(action), duplicate).outcome,
        )
    }

    @Test
    fun fullQueueRejectsMessageButBlocksAndOverflowsAction() {
        val full = (1L..MAX_PENDING_EFFECTS).map {
            PendingEffect(it, "message-$it", EffectKind.MESSAGE, it)
        }
        val message = PendingEffect(100, "new-message", EffectKind.MESSAGE, 100)
        assertEquals(EnqueueOutcome.MESSAGE_REJECTED, decideEffectEnqueue(full, emptyList(), message).outcome)

        val blocked = (1L..MAX_BLOCKED_ACTIONS).map {
            PendingEffect(it, "action-$it", EffectKind.ACTION, it)
        }
        val blockedDecision = decideEffectEnqueue(full, emptyList(), message.copy(kind = EffectKind.ACTION))
        assertEquals(EnqueueOutcome.ACTION_BLOCKED, blockedDecision.outcome)
        val overflow = decideEffectEnqueue(full, blocked, message.copy(kind = EffectKind.ACTION))
        assertEquals(EnqueueOutcome.ACTION_OVERFLOW, overflow.outcome)
        assertEquals(blocked, overflow.blockedActions)
    }

    @Test
    fun recoveryReplaysInOrderAndRetainsActionsWhenNoSpace() {
        val actions = (1L..2).map { PendingEffect(it, "action-$it", EffectKind.ACTION, it) }
        val recovered = recoverBlockedActions(emptyList(), actions)
        assertEquals(actions, recovered.effects)
        assertTrue(recovered.blockedActions.isEmpty())

        val full = (10L until 10L + MAX_PENDING_EFFECTS).map {
            PendingEffect(it, "message-$it", EffectKind.MESSAGE, it)
        }
        val retained = recoverBlockedActions(full, actions)
        assertEquals(actions, retained.blockedActions)
        assertEquals(EnqueueOutcome.ACTION_BLOCKED, retained.outcome)
    }
}
