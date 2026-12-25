package com.jasmine.core.workmanager

import androidx.work.Constraints
import androidx.work.NetworkType

fun connectedConstraints(): Constraints = Constraints.Builder()
    .setRequiredNetworkType(NetworkType.CONNECTED)
    .build()
