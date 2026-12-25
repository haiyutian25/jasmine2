package com.jasmine.core.workmanager

import androidx.hilt.work.HiltWorkerFactory
import androidx.work.Configuration

fun workManagerConfiguration(workerFactory: HiltWorkerFactory): Configuration =
    Configuration.Builder()
        .setWorkerFactory(workerFactory)
        .setMinimumLoggingLevel(android.util.Log.INFO)
        .build()
