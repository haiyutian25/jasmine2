package com.jasmine.domain.model

/**
 * 应用可以显示的语言。`SYSTEM` 用空的 languageTag 表示「跟随系统」。
 *
 * 语言本身存进系统「按应用设置的语言」里（Android 13+ 与系统设置共用，
 * 13 以下由 AppCompat 代存），所以不需要额外的本地存储。
 */
enum class AppLanguage(val languageTag: String) {
    /** 跟随系统。 */
    SYSTEM(""),

    /** 简体中文。 */
    CHINESE("zh"),

    /** English. */
    ENGLISH("en"),
}
