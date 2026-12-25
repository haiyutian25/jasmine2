package com.jasmine.core.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.lifecycle.compose.LifecycleResumeEffect
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
fun <E : Any> HandlePendingEffects(
    effects: List<PendingEffect<E>>,
    onConsumed: (id: Long) -> Unit,
    onHandleFailure: (id: Long, failure: EffectHandleFailure) -> Unit,
    handle: suspend (E) -> Unit,
) {
    val currentOnConsumed by rememberUpdatedState(onConsumed)
    val currentOnHandleFailure by rememberUpdatedState(onHandleFailure)
    val currentHandle by rememberUpdatedState(handle)
    val scope = rememberCoroutineScope()

    val first = effects.firstOrNull() ?: return
    LifecycleResumeEffect(first.id) {
        val job = scope.launch {
            if (first.kind == EffectKind.ACTION) {
                currentOnConsumed(first.id)
                try {
                    withContext(NonCancellable) { currentHandle(first.effect) }
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    currentOnHandleFailure(first.id, EffectHandleFailure.ACTION_FAILED)
                }
            } else {
                try {
                    currentHandle(first.effect)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    currentOnHandleFailure(first.id, EffectHandleFailure.MESSAGE_FAILED)
                    return@launch
                }
                currentOnConsumed(first.id)
            }
        }
        onPauseOrDispose { job.cancel() }
    }
}
