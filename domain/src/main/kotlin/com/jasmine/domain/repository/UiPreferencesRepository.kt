package com.jasmine.domain.repository

import com.jasmine.core.common.AppResult
import com.jasmine.domain.model.AppTheme
import com.jasmine.domain.model.NavigationStyle
import kotlinx.coroutines.flow.StateFlow

/**
 * 界面偏好的读写入口。与业务无关，只影响呈现，所以单独成一个仓库，
 * 不和模型接入配置混在一起。
 */
interface UiPreferencesRepository {
    /** 当前导航样式；读取失败时降级为默认值，不会抛给界面。 */
    val navigationStyle: StateFlow<NavigationStyle>

    /** 当前主题选择；读取失败时降级为跟随系统。 */
    val appTheme: StateFlow<AppTheme>

    suspend fun saveNavigationStyle(style: NavigationStyle): AppResult<Unit>

    suspend fun saveAppTheme(theme: AppTheme): AppResult<Unit>
}
