package com.jasmine.core.database

import android.content.Context
import androidx.room.Room
import androidx.room.RoomDatabase

object DatabaseFactory {
    inline fun <reified T : RoomDatabase> create(context: Context, name: String): T =
        Room.databaseBuilder(context, T::class.java, name).build()
}
