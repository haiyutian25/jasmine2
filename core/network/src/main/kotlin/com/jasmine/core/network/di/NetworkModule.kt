package com.jasmine.core.network.di

import com.jasmine.core.network.auth.AuthInterceptor
import com.jasmine.core.network.auth.AuthenticatedClient
import com.jasmine.core.network.auth.PublicClient
import com.jasmine.core.network.auth.RefreshClient
import com.jasmine.core.network.auth.TokenAuthenticator
import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import kotlinx.serialization.json.Json
import okhttp3.OkHttpClient
import java.util.concurrent.TimeUnit
import javax.inject.Singleton

@Module
@InstallIn(SingletonComponent::class)
object NetworkModule {
    @Provides
    @Singleton
    fun provideJson(): Json = Json {
        ignoreUnknownKeys = true
        explicitNulls = false
    }

    @Provides
    @Singleton
    fun provideBaseClient(): OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(10, TimeUnit.SECONDS)
        .readTimeout(15, TimeUnit.SECONDS)
        .writeTimeout(15, TimeUnit.SECONDS)
        .callTimeout(20, TimeUnit.SECONDS)
        .build()

    @Provides
    @Singleton
    @PublicClient
    fun providePublicClient(base: OkHttpClient): OkHttpClient = base

    @Provides
    @Singleton
    @RefreshClient
    fun provideRefreshClient(base: OkHttpClient): OkHttpClient = base.newBuilder().build()

    @Provides
    @Singleton
    @AuthenticatedClient
    fun provideAuthenticatedClient(
        base: OkHttpClient,
        interceptor: AuthInterceptor,
        authenticator: TokenAuthenticator,
    ): OkHttpClient = base.newBuilder()
        .addInterceptor(interceptor)
        .authenticator(authenticator)
        .build()
}
