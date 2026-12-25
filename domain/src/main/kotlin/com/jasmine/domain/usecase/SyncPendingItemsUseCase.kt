package com.jasmine.domain.usecase

import com.jasmine.core.common.AppError
import com.jasmine.core.common.AppResult
import com.jasmine.domain.repository.ItemRepository
import javax.inject.Inject

class SyncPendingItemsUseCase @Inject constructor(
    private val repository: ItemRepository,
) {
    suspend operator fun invoke(accountId: String, generation: Long): AppResult<Unit> {
        if (accountId.isBlank() || generation < 1) {
            return AppResult.Failure(AppError.Business("INVALID_SYNC_GENERATION"))
        }
        return repository.syncPending(accountId, generation)
    }
}
