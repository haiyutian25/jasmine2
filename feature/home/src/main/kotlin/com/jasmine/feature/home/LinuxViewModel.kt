package com.jasmine.feature.home

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.jasmine.domain.repository.LinuxRepository
import com.jasmine.domain.repository.LinuxResult
import com.jasmine.domain.repository.LinuxStatus
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

internal data class LinuxState(
    val status: LinuxStatus? = null,
    val busy: Boolean = false,
    val running: Boolean = false,
    val failed: Boolean = false,
    val result: LinuxResult? = null,
)

@HiltViewModel
internal class LinuxViewModel @Inject constructor(private val linux: LinuxRepository) : ViewModel() {
    private val state = MutableStateFlow(LinuxState())
    val uiState = state.asStateFlow()
    private var job: Job? = null

    init {
        refresh()
    }

    fun refresh() = perform { null }

    fun install() = perform { linux.install() }

    fun enable(value: Boolean) = perform {
        linux.enableForChat(value)
        null
    }

    fun run(command: String) = perform(running = true) { linux.run(command) }

    fun stop() {
        if (state.value.running) job?.cancel()
    }

    private fun perform(running: Boolean = false, action: suspend () -> LinuxResult?) {
        if (state.value.busy) return
        state.update { it.copy(busy = true, running = running, failed = false, result = null) }
        job = viewModelScope.launch {
            try {
                val result = action()
                val status = linux.status()
                state.update { it.copy(status = status, result = result) }
            } catch (error: CancellationException) {
                throw error
            } catch (_: Exception) {
                state.update { it.copy(failed = true) }
            } finally {
                state.update { it.copy(busy = false, running = false) }
            }
        }
    }
}
