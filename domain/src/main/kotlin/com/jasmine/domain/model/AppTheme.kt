package com.jasmine.domain.model

/**
 * 应用主题：跟随系统，或强制浅色 / 深色。属于用户偏好，保存在本机。
 */
enum class AppTheme {
    /** 跟随系统设置。 */
    SYSTEM,

    /** 始终浅色。 */
    LIGHT,

    /** 始终深色。 */
    DARK,
    ;

    /**
     * 在系统当前是否为深色时，这个选择最终是不是深色。
     *
     * @param systemDark 系统当前是否处于深色模式。
     */
    fun isDark(systemDark: Boolean): Boolean = when (this) {
        SYSTEM -> systemDark
        LIGHT -> false
        DARK -> true
    }
}
