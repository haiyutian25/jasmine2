package com.jasmine.data.di

import com.jasmine.data.remote.ItemBaseUrl
import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent

@Module
@InstallIn(SingletonComponent::class)
object DataNetworkModule {
    @Provides
    @ItemBaseUrl
    fun provideItemBaseUrl(): String = "https://jsonplaceholder.typicode.com/"
}
