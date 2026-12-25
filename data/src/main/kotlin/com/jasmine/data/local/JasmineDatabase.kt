package com.jasmine.data.local

import androidx.room.Database
import androidx.room.RoomDatabase

@Database(
    entities = [ItemEntity::class, FavoriteOutboxEntity::class],
    version = 1,
    exportSchema = true,
)
abstract class JasmineDatabase : RoomDatabase() {
    abstract fun itemDao(): ItemDao
    abstract fun outboxDao(): OutboxDao
}
