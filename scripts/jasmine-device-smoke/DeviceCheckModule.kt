package com.jasmine.data.di

import com.jasmine.core.network.auth.TokenRefreshHandler
import com.jasmine.data.agent.AgentChatRepositoryImpl
import com.jasmine.data.remote.DemoTokenRefreshHandler
import com.jasmine.data.remote.GitHubReleaseApi
import com.jasmine.data.remote.GitHubReleaseApiImpl
import com.jasmine.data.remote.ItemApi
import com.jasmine.data.remote.JsonPlaceholderItemApi
import com.jasmine.data.repository.AppLanguageRepositoryImpl
import com.jasmine.data.repository.AppLogRepositoryImpl
import com.jasmine.data.repository.AppUpdateRepositoryImpl
import com.jasmine.data.repository.CrashLogRepositoryImpl
import com.jasmine.data.repository.UiPreferencesRepositoryImpl
import com.jasmine.domain.repository.AgentChatRepository
import com.jasmine.domain.repository.AppLanguageRepository
import com.jasmine.domain.repository.AppLogRepository
import com.jasmine.domain.repository.AppUpdateRepository
import com.jasmine.domain.repository.CrashLogRepository
import com.jasmine.domain.repository.UiPreferencesRepository
import dagger.Binds
import dagger.Module
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import javax.inject.Singleton

@Module
@dagger.hilt.testing.TestInstallIn(components = [SingletonComponent::class], replaces = [RepositoryModule::class])
abstract class DeviceCheckModule {
    @Binds
    abstract fun bindItemApi(implementation: JsonPlaceholderItemApi): ItemApi

    @Binds
    abstract fun bindTokenRefreshHandler(implementation: DemoTokenRefreshHandler): TokenRefreshHandler

    @Binds
    @Singleton
    abstract fun bindUiPreferencesRepository(
        implementation: UiPreferencesRepositoryImpl,
    ): UiPreferencesRepository

    companion object {
        @dagger.Provides @Singleton
        fun testRepo(@dagger.hilt.android.qualifiers.ApplicationContext app: android.content.Context,
                     logger: com.jasmine.core.logger.Logger): AgentChatRepository {
            val isolated = object: android.content.ContextWrapper(app) {
                override fun getFilesDir() = java.io.File(app.cacheDir, "jasmine-pin-device-ctest").apply { mkdirs() }
                override fun getSharedPreferences(name: String, mode: Int) =
                    app.getSharedPreferences("jasmine-pin-device-ctest", mode)
            }
            return AgentChatRepositoryImpl(isolated, kotlinx.coroutines.Dispatchers.IO, logger)
        }
    }

    @Binds
    @Singleton
    abstract fun bindAppLanguageRepository(
        implementation: AppLanguageRepositoryImpl,
    ): AppLanguageRepository

    @Binds
    abstract fun bindGitHubReleaseApi(implementation: GitHubReleaseApiImpl): GitHubReleaseApi

    @Binds
    @Singleton
    abstract fun bindAppUpdateRepository(
        implementation: AppUpdateRepositoryImpl,
    ): AppUpdateRepository

    @Binds
    @Singleton
    abstract fun bindCrashLogRepository(
        implementation: CrashLogRepositoryImpl,
    ): CrashLogRepository

    @Binds
    @Singleton
    abstract fun bindAppLogRepository(
        implementation: AppLogRepositoryImpl,
    ): AppLogRepository
}

