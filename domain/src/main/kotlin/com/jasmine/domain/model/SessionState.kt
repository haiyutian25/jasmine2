package com.jasmine.domain.model

sealed interface SessionState {
    val generation: Long

    data class Loading(override val generation: Long) : SessionState
    data class Authenticated(override val generation: Long, val accountId: String) : SessionState
    data class Unauthenticated(override val generation: Long) : SessionState
    data class Unavailable(override val generation: Long) : SessionState
}
