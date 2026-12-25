package com.jasmine.data.local

import androidx.room.Dao
import androidx.room.Query

@Dao
interface OutboxDao {
    @Query("SELECT * FROM favorite_outbox WHERE accountId = :accountId AND generation = :generation ORDER BY rowid")
    suspend fun pending(accountId: String, generation: Long): List<FavoriteOutboxEntity>

    @Query("DELETE FROM favorite_outbox WHERE idempotencyKey = :idempotencyKey")
    suspend fun markSynced(idempotencyKey: String)

    @Query("DELETE FROM favorite_outbox WHERE accountId = :accountId")
    suspend fun deleteForAccount(accountId: String)
}
