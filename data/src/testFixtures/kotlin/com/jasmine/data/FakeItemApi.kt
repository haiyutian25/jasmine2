package com.jasmine.data

import com.jasmine.core.common.AppResult
import com.jasmine.data.remote.ItemApi
import com.jasmine.data.remote.ItemDto

class FakeItemApi : ItemApi {
    var fetchResult: AppResult<List<ItemDto>> = AppResult.Success(emptyList())
    val updateCalls = mutableListOf<Triple<Long, Boolean, String>>()
    var updateResult: AppResult<Unit> = AppResult.Success(Unit)

    override suspend fun fetchItems(): AppResult<List<ItemDto>> = fetchResult

    override suspend fun updateFavorite(
        itemId: Long,
        favorite: Boolean,
        idempotencyKey: String,
    ): AppResult<Unit> {
        updateCalls += Triple(itemId, favorite, idempotencyKey)
        return updateResult
    }
}
