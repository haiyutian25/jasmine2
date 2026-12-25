package com.jasmine.domain.repository

import com.jasmine.core.common.AppResult

interface SyncScheduler {
    fun scheduleFavoriteSync(): AppResult<Unit>
}
