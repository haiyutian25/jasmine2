package com.jasmine.data.di

import android.content.Context
import com.jasmine.core.database.DatabaseFactory
import com.jasmine.data.local.ItemDao
import com.jasmine.data.local.JasmineDatabase
import com.jasmine.data.local.OutboxDao
import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.android.qualifiers.ApplicationContext
import dagger.hilt.components.SingletonComponent
import javax.inject.Singleton

@Module
@InstallIn(SingletonComponent::class)
object DatabaseModule {
    @Provides
    @Singleton
    fun provideDatabase(@ApplicationContext context: Context): JasmineDatabase =
        DatabaseFactory.create(context, "jasmine.db")

    @Provides
    fun provideItemDao(database: JasmineDatabase): ItemDao = database.itemDao()

    @Provides
    fun provideOutboxDao(database: JasmineDatabase): OutboxDao = database.outboxDao()
}
