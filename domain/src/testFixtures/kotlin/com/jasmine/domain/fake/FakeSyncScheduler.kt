package com.jasmine.domain.fake

import com.jasmine.core.common.AppResult
import com.jasmine.domain.repository.SyncScheduler

class FakeSyncScheduler : SyncScheduler {
    val scheduleCalls = mutableListOf<Unit>()
    var scheduleResult: AppResult<Unit> = AppResult.Success(Unit)

    override fun scheduleFavoriteSync(): AppResult<Unit> {
        scheduleCalls += Unit
        return scheduleResult
    }
}
