package com.lhzkml.wuziqi

import com.jasmine.core.common.ApplicationScope
import com.jasmine.core.common.DefaultDispatcher
import com.jasmine.core.common.IoDispatcher
import com.jasmine.core.common.MainDispatcher
import com.jasmine.core.logger.Logger
import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineExceptionHandler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import javax.inject.Singleton

@Module
@InstallIn(SingletonComponent::class)
object AppModule {
    @Provides
    @IoDispatcher
    fun provideIoDispatcher(): CoroutineDispatcher = Dispatchers.IO

    @Provides
    @DefaultDispatcher
    fun provideDefaultDispatcher(): CoroutineDispatcher = Dispatchers.Default

    @Provides
    @MainDispatcher
    fun provideMainDispatcher(): CoroutineDispatcher = Dispatchers.Main

    @Provides
    @Singleton
    @ApplicationScope
    fun provideApplicationScope(
        @IoDispatcher dispatcher: CoroutineDispatcher,
        logger: Logger,
    ): CoroutineScope {
        val handler = CoroutineExceptionHandler { _, throwable ->
            logger.error("Uncaught application-scope coroutine failure", throwable)
        }
        return CoroutineScope(SupervisorJob() + dispatcher + handler)
    }
}
