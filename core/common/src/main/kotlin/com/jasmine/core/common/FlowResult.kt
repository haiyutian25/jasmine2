package com.jasmine.core.common

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.map
import kotlin.random.Random

fun <T> Flow<T>.asAppResult(
    mapError: (Exception) -> AppError,
): Flow<AppResult<T>> = map<T, AppResult<T>> { AppResult.Success(it) }
    .catch { cause ->
        when (cause) {
            is CancellationException -> throw cause
            is Exception -> emit(AppResult.Failure(mapError(cause)))
            else -> throw cause
        }
    }

class ResubscribePolicy(
    private val initialDelayMs: Long = 3_000,
    private val maxDelayMs: Long = 60_000,
    private val random: Random = Random.Default,
    val maxRetries: Int = 5,
    val shouldResubscribe: (AppError) -> Boolean = {
        it is AppError.Network && it.kind.transient
    },
) {
    init {
        require(initialDelayMs > 0) { "initialDelayMs must be positive to avoid a hot retry loop" }
        require(maxDelayMs >= initialDelayMs)
        require(maxRetries > 0)
    }

    fun delayFor(attempt: Int): Long {
        var base = initialDelayMs.coerceAtMost(maxDelayMs)
        repeat(attempt.coerceIn(0, 20)) {
            base = if (base >= maxDelayMs - base) maxDelayMs else base * 2
        }
        val jitter = base.toDouble() * (0.75 + random.nextDouble() * 0.5)
        return jitter.toLong().coerceIn(0, maxDelayMs)
    }

    companion object { val Default = ResubscribePolicy() }
}

fun <T> Flow<AppResult<T>>.resubscribeOnFailure(
    policy: ResubscribePolicy = ResubscribePolicy.Default,
): Flow<AppResult<T>> {
    val upstream = this
    return flow {
        var attempt = 0
        while (true) {
            var failure: AppError? = null
            upstream.collect { result ->
                when (result) {
                    is AppResult.Success -> {
                        attempt = 0
                        failure = null
                    }
                    is AppResult.Failure -> failure = result.error
                }
                emit(result)
            }
            val error = failure ?: return@flow
            if (!policy.shouldResubscribe(error)) return@flow
            if (attempt >= policy.maxRetries) return@flow
            delay(policy.delayFor(attempt))
            attempt++
        }
    }
}
