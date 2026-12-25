package com.jasmine.data.local

import androidx.room.Entity

@Entity(tableName = "favorite_outbox")
data class FavoriteOutboxEntity(
    @androidx.room.PrimaryKey val idempotencyKey: String,
    val accountId: String,
    val generation: Long,
    val itemId: Long,
    val favorite: Boolean,
)
