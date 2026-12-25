package com.jasmine.data

import android.content.Context
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.test.core.app.ApplicationProvider
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import androidx.work.WorkManager
import androidx.work.testing.WorkManagerTestInitHelper
import com.jasmine.core.common.AppResult
import com.jasmine.core.logger.Logger
import com.jasmine.data.local.ItemEntity
import com.jasmine.data.local.JasmineDatabase
import com.jasmine.data.local.LocalErrorMapper
import com.jasmine.data.remote.DemoAuthDataSource
import com.jasmine.data.remote.RemoteErrorMapper
import com.jasmine.data.repository.AccountCleanup
import com.jasmine.data.repository.SessionRepositoryImpl
import com.jasmine.domain.model.SessionState
import androidx.room.Room
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.util.UUID

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class SessionRepositoryIntegrationTest {
    private val context: Context = ApplicationProvider.getApplicationContext()
    private val logger = object : Logger {
        override fun warn(message: String) = Unit
        override fun error(message: String, throwable: Throwable?) = Unit
    }

    @Before
    fun initializeWorkManager() {
        WorkManagerTestInitHelper.initializeTestWorkManager(context)
    }

    @Test
    fun unavailableSessionIsRecoverableAndLogoutCleansAccountData() = runTest {
        val scope = TestScope(testScheduler)
        val dataStore = PreferenceDataStoreFactory.create(scope = scope.backgroundScope) {
            File(context.cacheDir, "session-${UUID.randomUUID()}.preferences_pb")
        }
        val database = Room.inMemoryDatabaseBuilder(context, JasmineDatabase::class.java).build()
        val repository = SessionRepositoryImpl(
            dataStore = dataStore,
            authDataSource = DemoAuthDataSource(RemoteErrorMapper(logger)),
            accountCleanup = AccountCleanup(
                WorkManager.getInstance(context),
                database.itemDao(),
                database.outboxDao(),
                LocalErrorMapper(logger),
            ),
            localErrorMapper = LocalErrorMapper(logger),
            applicationScope = scope.backgroundScope,
        )
        scope.advanceUntilIdle()

        dataStore.edit {
            it[stringPreferencesKey("account_id")] = "demo"
            it.remove(stringPreferencesKey("session_token"))
        }
        repository.restoreSession()
        assertTrue(repository.sessionState.value is SessionState.Unavailable)

        dataStore.edit { it[stringPreferencesKey("session_token")] = "demo-token" }
        repository.restoreSession()
        assertTrue(repository.sessionState.value is SessionState.Authenticated)

        database.itemDao().replaceItems("demo", listOf(ItemEntity("demo", 1, "title", "", false)))
        assertEquals(AppResult.Success(Unit), repository.logout())
        assertTrue(repository.sessionState.value is SessionState.Unauthenticated)
        assertTrue(database.itemDao().itemsForAccount("demo").isEmpty())
        database.close()
    }
}
