package com.jasmine.data.local

import androidx.room.Dao
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.Query
import androidx.room.Transaction
import kotlinx.coroutines.flow.Flow

@Dao
interface ItemDao {
    @Query("SELECT * FROM items WHERE accountId = :accountId ORDER BY id")
    fun observeItems(accountId: String): Flow<List<ItemEntity>>

    @Query("SELECT * FROM items WHERE accountId = :accountId")
    suspend fun itemsForAccount(accountId: String): List<ItemEntity>

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun upsert(items: List<ItemEntity>)

    @Query("DELETE FROM items WHERE accountId = :accountId")
    suspend fun deleteItems(accountId: String)

    @Transaction
    suspend fun replaceItems(accountId: String, items: List<ItemEntity>) {
        deleteItems(accountId)
        upsert(items)
    }

    @Query("UPDATE items SET isFavorite = :favorite WHERE accountId = :accountId AND id = :itemId")
    suspend fun updateFavorite(accountId: String, itemId: Long, favorite: Boolean)

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun insertOutbox(outbox: FavoriteOutboxEntity)

    @Transaction
    suspend fun setFavoriteAndEnqueue(
        accountId: String,
        itemId: Long,
        favorite: Boolean,
        outbox: FavoriteOutboxEntity,
    ) {
        updateFavorite(accountId, itemId, favorite)
        insertOutbox(outbox)
    }
}
