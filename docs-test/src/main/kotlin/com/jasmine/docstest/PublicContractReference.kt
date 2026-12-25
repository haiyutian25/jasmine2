package com.jasmine.docstest

import androidx.navigation.NavGraphBuilder
import com.jasmine.core.common.AppError
import com.jasmine.core.common.asAppResult
import com.jasmine.core.common.resubscribeOnFailure
import com.jasmine.core.ui.EffectKind
import com.jasmine.core.ui.PendingEffect
import com.jasmine.core.ui.decideEffectEnqueue
import com.jasmine.core.ui.recoverBlockedActions
import com.jasmine.feature.home.HomeDeepLinks
import com.jasmine.feature.home.homeGraph
import kotlinx.coroutines.flow.Flow

internal fun NavGraphBuilder.compilePublicNavigationContracts() {
    homeGraph()
}

internal val publicRoutes = listOf(HomeDeepLinks.parse(HomeDeepLinks.ENTRY_URI))

internal fun compilePublicEffectContracts() {
    val pending = PendingEffect(1, "public.message", EffectKind.MESSAGE, "message")
    val decision = decideEffectEnqueue(emptyList(), emptyList(), pending)
    recoverBlockedActions(decision.effects, decision.blockedActions)
}

internal fun Flow<Int>.compilePublicFlowContract(
    mapError: (Exception) -> AppError,
) = asAppResult(mapError).resubscribeOnFailure()
