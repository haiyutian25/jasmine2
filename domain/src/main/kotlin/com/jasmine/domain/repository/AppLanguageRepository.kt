package com.jasmine.domain.repository

import com.jasmine.domain.model.AppLanguage

/**
 * 应用语言的读写入口。语言由系统按应用保存，因此这里只做同步读写，没有 Flow：
 * 换语言时 Activity 会重建，界面自然读到新语言。
 */
interface AppLanguageRepository {
    /** 当前的设置（不是系统实际语言）。 */
    fun current(): AppLanguage

    fun set(language: AppLanguage)
}
