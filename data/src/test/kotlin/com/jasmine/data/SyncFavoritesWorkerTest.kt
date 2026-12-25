package com.jasmine.data

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.work.ListenableWorker
import androidx.work.WorkerFactory
import androidx.work.WorkerParameters
import androidx.work.testing.TestListenableWorkerBuilder
import androidx.work.workDataOf
import com.jasmine.core.common.AppError
import com.jasmine.core.common.AppResult
import com.jasmine.core.common.NetworkKind
import com.jasmine.core.logger.Logger
import com.jasmine.data.worker.SyncFavoritesWorker
import com.jasmine.domain.fake.FakeItemRepository
import com.jasmine.domain.fake.FakeSessionRepository
import com.jasmine.domain.model.SessionState
import com.jasmine.domain.usecase.SyncPendingItemsUseCase
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class SyncFavoritesWorkerTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    private val session = FakeSessionRepository()
    private val items = FakeItemRepository()
    private val logger = object : Logger {
        override fun warn(message: String) = Unit
        override fun error(message: String, throwable: Throwable?) = Unit
    }

    @Test
    fun staleGenerationFailsBeforeUploading() = runTest {
        session.emit(SessionState.Authenticated(8, "demo"))
        val result = worker().doWork()
        assertTrue(result is ListenableWorker.Result.Failure)
        assertTrue(items.syncCalls.isEmpty())
    }

    @Test
    fun currentGenerationUploadsOnceAndSucceeds() = runTest {
        session.emit(SessionState.Authenticated(7, "demo"))
        val result = worker().doWork()
        assertTrue(result is ListenableWorker.Result.Success)
        assertEquals(listOf("demo" to 7L), items.syncCalls)
    }

    @Test
    fun transientFailureRetriesUntilAttemptLimitThenFails() = runTest {
        session.emit(SessionState.Authenticated(7, "demo"))
        items.syncResult = AppResult.Failure(AppError.Network(NetworkKind.TIMEOUT))
        assertTrue(worker(runAttemptCount = 0).doWork() is ListenableWorker.Result.Retry)
        assertTrue(worker(runAttemptCount = 4).doWork() is ListenableWorker.Result.Failure)
    }

    private fun worker(runAttemptCount: Int = 0): SyncFavoritesWorker {
        val useCase = SyncPendingItemsUseCase(items)
        val factory = object : WorkerFactory() {
            override fun createWorker(
                appContext: Context,
                workerClassName: String,
                workerParameters: WorkerParameters,
            ): ListenableWorker = SyncFavoritesWorker(
                appContext,
                workerParameters,
                useCase,
                session,
                logger,
            )
        }
        return TestListenableWorkerBuilder<SyncFavoritesWorker>(context)
            .setWorkerFactory(factory)
            .setInputData(
                workDataOf(
                    SyncFavoritesWorker.KEY_ACCOUNT_ID to "demo",
                    SyncFavoritesWorker.KEY_GENERATION to 7L,
                ),
            )
            .setRunAttemptCount(runAttemptCount)
            .build()
    }
}
