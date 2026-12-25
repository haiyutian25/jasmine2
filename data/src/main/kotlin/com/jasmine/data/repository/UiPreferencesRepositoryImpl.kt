package com.jasmine.data.repository

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.emptyPreferences
import androidx.datastore.preferences.core.stringPreferencesKey
import com.jasmine.core.common.AppResult
import com.jasmine.core.common.ApplicationScope
import com.jasmine.core.common.safeCall
import com.jasmine.core.logger.Logger
import com.jasmine.data.local.LocalErrorMapper
import com.jasmine.domain.model.AppTheme
import com.jasmine.domain.model.NavigationStyle
import com.jasmine.domain.repository.UiPreferencesRepository
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import javax.inject.Inject
import javax.inject.Singleton

/**
 * 界面偏好保存在本地 DataStore。读取失败时降级为默认样式并记一条日志，
 * 不把失败当成「用户选了别的」。
 */
@Singleton
class UiPreferencesRepositoryImpl @Inject constructor(
    private val dataStore: DataStore<Preferences>,
    @ApplicationScope scope: CoroutineScope,
    private val localErrorMapper: LocalErrorMapper,
    private val logger: Logger,
) : UiPreferencesRepository {
    private val state: StateFlow<NavigationStyle> = dataStore.data
        .catch { cause ->
            if (cause is CancellationException) throw cause
            logger.error("UI preferences unavailable (${cause.javaClass.simpleName})", cause)
            emit(emptyPreferences())
        }
        .map { preferences -> preferences[NAVIGATION_STYLE].toNavigationStyle() }
        .stateIn(scope, SharingStarted.Eagerly, NavigationStyle.SPRING)

    private val themeState: StateFlow<AppTheme> = dataStore.data
        .catch { cause ->
            if (cause is CancellationException) throw cause
            logger.error("UI preferences unavailable (${cause.javaClass.simpleName})", cause)
            emit(emptyPreferences())
        }
        .map { preferences -> preferences[APP_THEME].toAppTheme() }
        .stateIn(scope, SharingStarted.Eagerly, AppTheme.SYSTEM)

    override val navigationStyle: StateFlow<NavigationStyle> = state

    override val appTheme: StateFlow<AppTheme> = themeState

    override suspend fun saveNavigationStyle(style: NavigationStyle): AppResult<Unit> =
        safeCall(localErrorMapper::map) {
            dataStore.edit { preferences ->
                preferences[NAVIGATION_STYLE] = style.name
            }
            return@safeCall Unit
        }

    override suspend fun saveAppTheme(theme: AppTheme): AppResult<Unit> =
        safeCall(localErrorMapper::map) {
            dataStore.edit { preferences ->
                preferences[APP_THEME] = theme.name
            }
            return@safeCall Unit
        }

    private companion object {
        val NAVIGATION_STYLE = stringPreferencesKey("ui.navigationStyle")
        val APP_THEME = stringPreferencesKey("ui.appTheme")
    }
}

/** 存储值的大小写不做要求；无法识别时退回默认样式。 */
private fun String?.toNavigationStyle(): NavigationStyle =
    NavigationStyle.entries.firstOrNull { it.name.equals(this, ignoreCase = true) }
        ?: NavigationStyle.SPRING

/** 存储值的大小写不做要求；无法识别时退回跟随系统。 */
private fun String?.toAppTheme(): AppTheme =
    AppTheme.entries.firstOrNull { it.name.equals(this, ignoreCase = true) }
        ?: AppTheme.SYSTEM
