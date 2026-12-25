package com.jasmine.data.di

import com.jasmine.core.network.auth.TokenProvider
import com.jasmine.data.repository.SessionRepositoryImpl
import com.jasmine.domain.repository.SessionRepository
import dagger.Binds
import dagger.Module
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import javax.inject.Singleton

@Module
@InstallIn(SingletonComponent::class)
abstract class SessionModule {
    @Binds
    @Singleton
    abstract fun bindSessionRepository(implementation: SessionRepositoryImpl): SessionRepository

    @Binds
    @Singleton
    abstract fun bindTokenProvider(implementation: SessionRepositoryImpl): TokenProvider
}
