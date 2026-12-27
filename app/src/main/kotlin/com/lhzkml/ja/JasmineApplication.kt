package com.lhzkml.ja

import android.app.Application
import androidx.hilt.work.HiltWorkerFactory
import androidx.work.Configuration
import com.jasmine.core.logger.Logger
import com.jasmine.core.workmanager.workManagerConfiguration
import com.jasmine.domain.repository.CrashLogRepository
import dagger.hilt.android.HiltAndroidApp
import javax.inject.Inject

@HiltAndroidApp
class JasmineApplication : Application(), Configuration.Provider {
    @Inject lateinit var workerFactory: HiltWorkerFactory
    @Inject lateinit var logger: Logger
    @Inject lateinit var crashLogRepository: CrashLogRepository

    override val workManagerConfiguration: Configuration
        get() = workManagerConfiguration(workerFactory)

    override fun onCreate() {
        super.onCreate()
        installCrashHandler()
        logger.info("Application created, BqLog engine: {}", logger.engineInfo())
    }

    private fun installCrashHandler() {
        val current = Thread.getDefaultUncaughtExceptionHandler()
        if (current is CrashCapturingHandler) return
        Thread.setDefaultUncaughtExceptionHandler(
            CrashCapturingHandler(current) { thread, throwable ->
                val snapshot = logger.snapshot()
                crashLogRepository.captureCrash(thread, throwable, snapshot)
                logger.error("Uncaught exception on thread ${thread.name}", throwable)
                logger.flush()
            },
        )
    }
}
