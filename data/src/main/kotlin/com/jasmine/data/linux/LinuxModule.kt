package com.jasmine.data.linux

import com.jasmine.domain.repository.LinuxRepository
import dagger.Binds
import dagger.Module
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent

@Module
@InstallIn(SingletonComponent::class)
internal interface LinuxModule {
    @Binds
    fun bindLinux(environment: LinuxEnvironment): LinuxRepository
}
