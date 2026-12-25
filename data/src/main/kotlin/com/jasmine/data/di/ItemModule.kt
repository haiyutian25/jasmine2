package com.jasmine.data.di

import com.jasmine.data.repository.ItemRepositoryImpl
import com.jasmine.data.repository.WorkManagerSyncScheduler
import com.jasmine.domain.repository.ItemRepository
import com.jasmine.domain.repository.SyncScheduler
import dagger.Binds
import dagger.Module
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import javax.inject.Singleton

@Module
@InstallIn(SingletonComponent::class)
abstract class ItemModule {
    @Binds
    @Singleton
    abstract fun bindItemRepository(implementation: ItemRepositoryImpl): ItemRepository

    @Binds
    abstract fun bindSyncScheduler(implementation: WorkManagerSyncScheduler): SyncScheduler
}
