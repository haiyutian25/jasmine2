package com.jasmine.core.ui

import androidx.activity.ComponentActivity
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.testing.TestLifecycleOwner
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class HandlePendingEffectsLifecycleTest {
    @get:Rule
    val composeRule = createAndroidComposeRule<ComponentActivity>()

    @Test
    fun messageWaitsForResumeAndConsumesAfterHandling() = runTest {
        val events = mutableListOf<String>()
        val effects = mutableStateOf(listOf(PendingEffect(1, "message", EffectKind.MESSAGE, "hello")))
        val owner = setEffects(effects, onConsumed = { events += "consumed" }) {
            events += "handled"
        }

        composeRule.runOnIdle { assertEquals(emptyList<String>(), events) }
        owner.setCurrentState(Lifecycle.State.RESUMED)
        composeRule.waitForIdle()
        assertEquals(listOf("handled", "consumed"), events)
        composeRule.runOnIdle { assertEquals(emptyList<PendingEffect<String>>(), effects.value) }
    }

    @Test
    fun pauseSuspendsMessageWorkAndResumeRetriesWithoutConsumption() = runTest {
        var starts = 0
        var cancellations = 0
        val consumed = mutableListOf<Long>()
        val effects = mutableStateOf(listOf(PendingEffect(1, "message", EffectKind.MESSAGE, "hello")))
        val owner = setEffects(effects, onConsumed = consumed::add) {
            starts++
            try {
                awaitCancellation()
            } finally {
                cancellations++
            }
        }

        owner.setCurrentState(Lifecycle.State.RESUMED)
        composeRule.waitForIdle()
        assertEquals(1, starts)
        owner.setCurrentState(Lifecycle.State.STARTED)
        composeRule.waitForIdle()
        assertEquals(1, cancellations)
        assertEquals(emptyList<Long>(), consumed)
        assertEquals(1, effects.value.size)

        owner.setCurrentState(Lifecycle.State.RESUMED)
        composeRule.waitForIdle()
        assertEquals(2, starts)
        assertEquals(emptyList<Long>(), consumed)
    }

    @Test
    fun actionIsConsumedBeforeExecutionAndNeverReplays() = runTest {
        val events = mutableListOf<String>()
        val effects = mutableStateOf(listOf(PendingEffect(1, "action", EffectKind.ACTION, "navigate")))
        val owner = setEffects(effects, onConsumed = { events += "consumed" }) {
            events += "handled"
        }

        owner.setCurrentState(Lifecycle.State.RESUMED)
        composeRule.waitForIdle()
        assertEquals(listOf("consumed", "handled"), events)

        owner.setCurrentState(Lifecycle.State.STARTED)
        owner.setCurrentState(Lifecycle.State.RESUMED)
        composeRule.waitForIdle()
        assertEquals(listOf("consumed", "handled"), events)
        assertEquals(emptyList<PendingEffect<String>>(), effects.value)
    }

    private fun setEffects(
        effects: MutableState<List<PendingEffect<String>>>,
        onConsumed: (Long) -> Unit,
        handle: suspend (String) -> Unit,
    ): TestLifecycleOwner {
        lateinit var owner: TestLifecycleOwner
        composeRule.setContent {
            val lifecycleOwner = remember { TestLifecycleOwner(Lifecycle.State.STARTED) }
            owner = lifecycleOwner
            CompositionLocalProvider(LocalLifecycleOwner provides lifecycleOwner) {
                HandlePendingEffects(
                    effects = effects.value,
                    onConsumed = { id ->
                        onConsumed(id)
                        effects.value = effects.value.filterNot { it.id == id }
                    },
                    onHandleFailure = { _, _ -> },
                    handle = handle,
                )
            }
        }
        return owner
    }
}
