package com.lhzkml.wuziqi

import androidx.lifecycle.SavedStateHandle
import com.jasmine.core.logger.Logger
import com.jasmine.domain.fake.FakeUiPreferencesRepository
import com.jasmine.feature.home.HomeDeepLinks
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AppViewModelTest {
    private val logger = object : Logger {
        override fun warn(message: String) = Unit
        override fun error(message: String, throwable: Throwable?) = Unit
    }

    @Test
    fun deepLinkSurvivesProcessDeathUntilConsumed() {
        val handle = SavedStateHandle()
        val first = AppViewModel(handle, logger, FakeUiPreferencesRepository())
        first.onEvent(AppUiEvent.DeepLinkReceived(HomeDeepLinks.ENTRY_URI))
        assertEquals(HomeDeepLinks.ENTRY_URI, first.uiState.value.pendingDeepLink)

        val restored = AppViewModel(handle, logger, FakeUiPreferencesRepository())
        assertEquals(HomeDeepLinks.ENTRY_URI, restored.uiState.value.pendingDeepLink)
        restored.onEvent(AppUiEvent.PendingDeepLinkConsumed(HomeDeepLinks.ENTRY_URI))
        assertNull(restored.uiState.value.pendingDeepLink)
    }

    @Test
    fun rejectedDeepLinkIsNotPersisted() {
        val viewModel = AppViewModel(SavedStateHandle(), logger, FakeUiPreferencesRepository())
        viewModel.onEvent(AppUiEvent.DeepLinkReceived("https://example.com/home"))
        assertNull(viewModel.uiState.value.pendingDeepLink)
    }
}
