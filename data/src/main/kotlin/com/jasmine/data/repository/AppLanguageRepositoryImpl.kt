package com.jasmine.data.repository

import androidx.appcompat.app.AppCompatDelegate
import androidx.core.os.LocaleListCompat
import com.jasmine.domain.model.AppLanguage
import com.jasmine.domain.repository.AppLanguageRepository
import javax.inject.Inject
import javax.inject.Singleton

/**
 * 语言交给 AppCompat 的「按应用设置语言」：Android 13+ 就是系统设置里那个开关，
 * 13 以下由清单里的 `AppLocalesMetadataHolderService` + `autoStoreLocales` 代存。
 * 切换后 AppCompat 会让 Activity 重建，所有 string 资源按新语言重新解析。
 */
@Singleton
class AppLanguageRepositoryImpl @Inject constructor() : AppLanguageRepository {

    override fun current(): AppLanguage {
        val locale = AppCompatDelegate.getApplicationLocales()[0] ?: return AppLanguage.SYSTEM
        return AppLanguage.entries.firstOrNull {
            it != AppLanguage.SYSTEM && it.languageTag == locale.language
        } ?: AppLanguage.SYSTEM
    }

    override fun set(language: AppLanguage) {
        // 空 tag 生成空 LocaleList，AppCompat 据此退回跟随系统
        AppCompatDelegate.setApplicationLocales(
            LocaleListCompat.forLanguageTags(language.languageTag),
        )
    }
}
