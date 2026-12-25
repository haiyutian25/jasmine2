package com.lhzkml.wuziqi

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.rememberNavController
import com.jasmine.feature.home.HomeRoute
import com.jasmine.feature.home.homeGraph

@Composable
internal fun AppNavigation(
    state: AppUiState,
    onEvent: (AppUiEvent) -> Unit,
) {
    val navController = rememberNavController()

    LaunchedEffect(state.pendingDeepLink) {
        val pending = state.pendingDeepLink ?: return@LaunchedEffect
        if (DeepLinkRegistry.resolve(pending) != null) {
            navController.navigate(HomeRoute) {
                launchSingleTop = true
                popUpTo(HomeRoute) { inclusive = false }
            }
            onEvent(AppUiEvent.PendingDeepLinkConsumed(pending))
        }
    }

    NavHost(navController = navController, startDestination = HomeRoute) {
        homeGraph()
    }
}
