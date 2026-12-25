package com.jasmine.core.ui

const val MAX_PENDING_EFFECTS: Int = 32
const val MAX_BLOCKED_ACTIONS: Int = 32

enum class EffectKind { MESSAGE, ACTION }

data class PendingEffect<out E : Any>(
    val id: Long,
    val key: String,
    val kind: EffectKind,
    val effect: E,
)

enum class EnqueueOutcome { ENQUEUED, MERGED, MESSAGE_REJECTED, ACTION_BLOCKED, ACTION_OVERFLOW }

data class EnqueueDecision<out E : Any>(
    val effects: List<PendingEffect<E>>,
    val blockedActions: List<PendingEffect<E>>,
    val outcome: EnqueueOutcome,
)

fun <E : Any> decideEffectEnqueue(
    current: List<PendingEffect<E>>,
    blockedActions: List<PendingEffect<E>>,
    pending: PendingEffect<E>,
): EnqueueDecision<E> {
    if ((current + blockedActions).any { it.kind == pending.kind && it.key == pending.key }) {
        return EnqueueDecision(current, blockedActions, EnqueueOutcome.MERGED)
    }
    if (current.size < MAX_PENDING_EFFECTS) {
        val next = if (pending.kind == EffectKind.ACTION) {
            val index = current.indexOfFirst { it.kind == EffectKind.MESSAGE }
            if (index < 0) current + pending
            else current.toMutableList().apply { add(index, pending) }
        } else {
            current + pending
        }
        return EnqueueDecision(next, blockedActions, EnqueueOutcome.ENQUEUED)
    }
    return when (pending.kind) {
        EffectKind.MESSAGE -> EnqueueDecision(current, blockedActions, EnqueueOutcome.MESSAGE_REJECTED)
        EffectKind.ACTION -> if (blockedActions.size < MAX_BLOCKED_ACTIONS) {
            EnqueueDecision(current, blockedActions + pending, EnqueueOutcome.ACTION_BLOCKED)
        } else {
            EnqueueDecision(current, blockedActions, EnqueueOutcome.ACTION_OVERFLOW)
        }
    }
}

fun <E : Any> recoverBlockedActions(
    current: List<PendingEffect<E>>,
    blockedActions: List<PendingEffect<E>>,
): EnqueueDecision<E> {
    var effects = current
    val remaining = mutableListOf<PendingEffect<E>>()
    blockedActions.forEach { blocked ->
        val decision = decideEffectEnqueue(effects, emptyList(), blocked)
        when (decision.outcome) {
            EnqueueOutcome.ENQUEUED -> effects = decision.effects
            EnqueueOutcome.ACTION_OVERFLOW, EnqueueOutcome.ACTION_BLOCKED -> remaining += blocked
            EnqueueOutcome.MERGED, EnqueueOutcome.MESSAGE_REJECTED -> Unit
        }
    }
    return EnqueueDecision(
        effects = effects,
        blockedActions = remaining,
        outcome = if (remaining.isEmpty()) EnqueueOutcome.ENQUEUED else EnqueueOutcome.ACTION_BLOCKED,
    )
}

enum class EffectHandleFailure { NONE, ACTION_FAILED, MESSAGE_FAILED }
