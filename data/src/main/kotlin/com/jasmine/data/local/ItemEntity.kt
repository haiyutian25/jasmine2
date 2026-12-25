package com.jasmine.data.local

import androidx.room.Entity

@Entity(tableName = "items", primaryKeys = ["accountId", "id"])
data class ItemEntity(
    val accountId: String,
    val id: Long,
    val title: String,
    val body: String,
    val isFavorite: Boolean,
)
