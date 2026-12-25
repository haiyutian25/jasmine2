package com.jasmine.domain.repository

import com.jasmine.core.common.AppResult
import com.jasmine.domain.model.Item
import kotlinx.coroutines.flow.Flow

interface ItemRepository {
    fun observeItems(): Flow<AppResult<List<Item>>>
    suspend fun refreshItems(): AppResult<Unit>
    suspend fun setFavorite(itemId: Long, favorite: Boolean): AppResult<Unit>
    suspend fun syncPending(accountId: String, generation: Long): AppResult<Unit>
}
