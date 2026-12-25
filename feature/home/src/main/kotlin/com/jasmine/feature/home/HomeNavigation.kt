package com.jasmine.feature.home

import androidx.navigation.NavGraphBuilder
import androidx.navigation.compose.composable
import androidx.navigation.navDeepLink
import kotlinx.serialization.Serializable

@Serializable
data object HomeRoute

fun NavGraphBuilder.homeGraph() {
    composable<HomeRoute>(
        deepLinks = listOf(navDeepLink { uriPattern = HomeDeepLinks.PATTERN }),
    ) {
        HomeScreen()
    }
}
