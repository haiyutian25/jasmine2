package com.jasmine.domain.usecase

import com.jasmine.core.common.AppResult
import com.jasmine.domain.repository.ItemRepository
import com.jasmine.domain.repository.SyncScheduler
import javax.inject.Inject

class ToggleFavoriteUseCase @Inject constructor(
    private val repository: ItemRepository,
    private val syncScheduler: SyncScheduler,
) {
    suspend operator fun invoke(itemId: Long, favorite: Boolean): AppResult<Unit> {
        return when (val write = repository.setFavorite(itemId, favorite)) {
            is AppResult.Failure -> write
            is AppResult.Success -> syncScheduler.scheduleFavoriteSync()
        }
    }
}
