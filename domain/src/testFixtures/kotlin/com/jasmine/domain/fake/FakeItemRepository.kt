package com.jasmine.domain.fake

import com.jasmine.core.common.AppResult
import com.jasmine.domain.model.Item
import com.jasmine.domain.repository.ItemRepository
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

class FakeItemRepository : ItemRepository {
    private val results = MutableStateFlow<AppResult<List<Item>>>(AppResult.Success(emptyList()))
    val refreshCalls = mutableListOf<Unit>()
    val favoriteCalls = mutableListOf<Pair<Long, Boolean>>()
    val syncCalls = mutableListOf<Pair<String, Long>>()
    var refreshResult: AppResult<Unit> = AppResult.Success(Unit)
    var favoriteResult: AppResult<Unit> = AppResult.Success(Unit)
    var syncResult: AppResult<Unit> = AppResult.Success(Unit)

    fun observeResults(): StateFlow<AppResult<List<Item>>> = results.asStateFlow()

    fun emit(result: AppResult<List<Item>>) {
        results.value = result
    }

    override fun observeItems() = results

    override suspend fun refreshItems(): AppResult<Unit> {
        refreshCalls += Unit
        return refreshResult
    }

    override suspend fun setFavorite(itemId: Long, favorite: Boolean): AppResult<Unit> {
        favoriteCalls += itemId to favorite
        if (favoriteResult is AppResult.Success) {
            val current = (results.value as? AppResult.Success)?.data.orEmpty()
            emit(AppResult.Success(current.map { if (it.id == itemId) it.copy(isFavorite = favorite) else it }))
        }
        return favoriteResult
    }

    override suspend fun syncPending(accountId: String, generation: Long): AppResult<Unit> {
        syncCalls += accountId to generation
        return syncResult
    }
}
