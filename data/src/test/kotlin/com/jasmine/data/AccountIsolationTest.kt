package com.jasmine.data

import android.content.Context
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import com.jasmine.data.local.FavoriteOutboxEntity
import com.jasmine.data.local.ItemEntity
import com.jasmine.data.local.JasmineDatabase
import kotlinx.coroutines.test.runTest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class AccountIsolationTest {
    private lateinit var database: JasmineDatabase

    @Before
    fun createDatabase() {
        database = Room.inMemoryDatabaseBuilder(
            ApplicationProvider.getApplicationContext<Context>(),
            JasmineDatabase::class.java,
        ).build()
    }

    @After
    fun closeDatabase() {
        database.close()
    }

    @Test
    fun itemsAndOutboxDoNotCrossAccounts() = runTest {
        database.itemDao().replaceItems(
            "account-a",
            listOf(ItemEntity("account-a", 1, "A", "body", false)),
        )
        database.itemDao().replaceItems(
            "account-b",
            listOf(ItemEntity("account-b", 1, "B", "body", true)),
        )
        database.itemDao().setFavoriteAndEnqueue(
            accountId = "account-a",
            itemId = 1,
            favorite = true,
            outbox = FavoriteOutboxEntity("key-a", "account-a", 7, 1, true),
        )

        assertEquals("A", database.itemDao().itemsForAccount("account-a").single().title)
        assertEquals("B", database.itemDao().itemsForAccount("account-b").single().title)
        assertEquals(1, database.outboxDao().pending("account-a", 7).size)
        assertTrue(database.outboxDao().pending("account-a", 8).isEmpty())
        assertTrue(database.outboxDao().pending("account-b", 7).isEmpty())
    }

    @Test
    fun accountCleanupRemovesOnlyThatAccountData() = runTest {
        listOf("account-a", "account-b").forEach { account ->
            database.itemDao().replaceItems(account, listOf(ItemEntity(account, 1, account, "", false)))
            database.itemDao().insertOutbox(FavoriteOutboxEntity("key-$account", account, 1, 1, true))
        }
        database.outboxDao().deleteForAccount("account-a")
        database.itemDao().deleteItems("account-a")

        assertTrue(database.itemDao().itemsForAccount("account-a").isEmpty())
        assertTrue(database.outboxDao().pending("account-a", 1).isEmpty())
        assertEquals(1, database.itemDao().itemsForAccount("account-b").size)
        assertEquals(1, database.outboxDao().pending("account-b", 1).size)
    }
}
