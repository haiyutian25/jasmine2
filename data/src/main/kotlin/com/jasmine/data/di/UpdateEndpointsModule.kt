package com.jasmine.data.di

import android.os.Build
import com.jasmine.data.remote.GitHubReleaseEndpoints
import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import java.time.Clock
import javax.inject.Singleton

/**
 * 更新检查指向的 GitHub 仓库地址。
 *
 * 单独做成一个可注入的值，测试里就能指向 MockWebServer，不用改实现里的常量。
 */
@Module
@InstallIn(SingletonComponent::class)
object UpdateEndpointsModule {
    @Provides
    @Singleton
    fun provideGitHubReleaseEndpoints(): GitHubReleaseEndpoints =
        GitHubReleaseEndpoints(supportedAbis = Build.SUPPORTED_ABIS.toList())

    @Provides
    fun provideClock(): Clock = Clock.systemUTC()
}
