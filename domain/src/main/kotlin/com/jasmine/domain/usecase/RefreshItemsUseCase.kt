package com.jasmine.domain.usecase

import com.jasmine.core.common.AppResult
import com.jasmine.domain.repository.ItemRepository
import javax.inject.Inject

class RefreshItemsUseCase @Inject constructor(
    private val repository: ItemRepository,
) {
    suspend operator fun invoke(): AppResult<Unit> = repository.refreshItems()
}
