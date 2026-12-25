package com.jasmine.domain.usecase

import com.jasmine.core.common.AppResult
import com.jasmine.domain.model.Item
import com.jasmine.domain.repository.ItemRepository
import kotlinx.coroutines.flow.Flow
import javax.inject.Inject

class ObserveItemsUseCase @Inject constructor(
    private val repository: ItemRepository,
) {
    operator fun invoke(): Flow<AppResult<List<Item>>> = repository.observeItems()
}
