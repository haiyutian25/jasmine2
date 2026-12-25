package com.lhzkml.wuziqi

internal data class AppUiState(
    val pendingDeepLink: String? = null,
)

internal sealed interface AppUiEvent {
    data class DeepLinkReceived(val rawUri: String) : AppUiEvent
    data class PendingDeepLinkConsumed(val normalizedUri: String) : AppUiEvent
}
