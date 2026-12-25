package com.jasmine.domain.fake

import com.jasmine.domain.model.AppLanguage
import com.jasmine.domain.repository.AppLanguageRepository

class FakeAppLanguageRepository(
    initial: AppLanguage = AppLanguage.SYSTEM,
) : AppLanguageRepository {
    var language: AppLanguage = initial
        private set

    val saved = mutableListOf<AppLanguage>()

    override fun current(): AppLanguage = language

    override fun set(language: AppLanguage) {
        saved += language
        this.language = language
    }
}
