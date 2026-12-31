package com.jasmine.data.linux

import com.jasmine.domain.model.ChatStreamEvent
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import kotlinx.coroutines.CancellationException
import uniffi.agent_ffi.FfiLinuxControl
import uniffi.agent_ffi.FfiLinuxHost
import uniffi.agent_ffi.FfiLinuxResult

/** One host per chat turn. Only Rust worker threads wait here, never the UI thread. */
internal class LinuxHost(
    private val linux: LinuxEnvironment,
    private val active: () -> Boolean,
    private val send: (ChatStreamEvent.LinuxRequest) -> Boolean,
) : FfiLinuxHost {
    override fun confirm(command: String, purpose: String, control: FfiLinuxControl): Boolean = control.use {
        try {
            if (!active() || !linux.enabled || control.cancelled()) return false
            val decision = CompletableFuture<Boolean>()
            if (!send(ChatStreamEvent.LinuxRequest(command, purpose) { decision.complete(it) })) return false
            while (active() && linux.enabled && !control.cancelled()) {
                try {
                    return decision.get(100, TimeUnit.MILLISECONDS) && linux.enabled && active()
                } catch (_: TimeoutException) {
                    // Cancellation must also unblock a prompt with no answer.
                }
            }
            false
        } catch (error: CancellationException) {
            throw error
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
            false
        } catch (_: Exception) {
            false
        }
    }

    override fun execute(command: String, control: FfiLinuxControl): FfiLinuxResult = control.use {
        try {
            val result = linux.runForChat(command) { !active() || control.cancelled() }
            FfiLinuxResult(result.exitCode, result.output)
        } catch (error: CancellationException) {
            throw error
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
            FfiLinuxResult(130, "Cancelled")
        } catch (_: Exception) {
            FfiLinuxResult(125, "Linux command could not start. Check the local environment in Settings.")
        }
    }
}
