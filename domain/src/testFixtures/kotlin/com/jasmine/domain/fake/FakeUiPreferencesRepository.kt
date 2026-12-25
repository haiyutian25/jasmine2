package com.jasmine.domain.fake

import com.jasmine.core.common.AppResult
import com.jasmine.domain.model.AppTheme
import com.jasmine.domain.model.NavigationStyle
import com.jasmine.domain.repository.UiPreferencesRepository
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

class FakeUiPreferencesRepository(
    initial: NavigationStyle = NavigationStyle.SPRING,
    initialTheme: AppTheme = AppTheme.SYSTEM,
) : UiPreferencesRepository {
    private val state = MutableStateFlow(initial)
    private val theme = MutableStateFlow(initialTheme)
    override val navigationStyle: StateFlow<NavigationStyle> = state.asStateFlow()
    override val appTheme: StateFlow<AppTheme> = theme.asStateFlow()

    val saved = mutableListOf<NavigationStyle>()
    val savedThemes = mutableListOf<AppTheme>()
    var saveResult: AppResult<Unit> = AppResult.Success(Unit)

    override suspend fun saveAppTheme(theme: AppTheme): AppResult<Unit> {
        savedThemes += theme
        return when (val result = saveResult) {
            is AppResult.Success -> {
                this.theme.value = theme
                result
            }

            is AppResult.Failure -> result
        }
    }

    override suspend fun saveNavigationStyle(style: NavigationStyle): AppResult<Unit> {
        saved += style
        return when (val result = saveResult) {
            is AppResult.Success -> {
                state.value = style
                result
            }

            is AppResult.Failure -> result
        }
    }
}
