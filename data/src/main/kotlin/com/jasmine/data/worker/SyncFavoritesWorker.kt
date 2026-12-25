package com.jasmine.data.worker

import android.content.Context
import androidx.hilt.work.HiltWorker
import androidx.work.CoroutineWorker
import androidx.work.WorkerParameters
import com.jasmine.core.common.AppError
import com.jasmine.core.common.AppResult
import com.jasmine.core.logger.Logger
import com.jasmine.domain.model.SessionState
import com.jasmine.domain.repository.SessionRepository
import com.jasmine.domain.usecase.SyncPendingItemsUseCase
import dagger.assisted.Assisted
import dagger.assisted.AssistedInject

@HiltWorker
class SyncFavoritesWorker @AssistedInject constructor(
    @Assisted context: Context,
    @Assisted parameters: WorkerParameters,
    private val syncPendingItems: SyncPendingItemsUseCase,
    private val sessionRepository: SessionRepository,
    private val logger: Logger,
) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        val accountId = inputData.getString(KEY_ACCOUNT_ID) ?: return Result.failure()
        val generation = inputData.getLong(KEY_GENERATION, INVALID_GENERATION)
        if (generation == INVALID_GENERATION || !isCurrent(accountId, generation)) return Result.failure()

        return when (val result = syncPendingItems(accountId, generation)) {
            is AppResult.Success -> {
                if (isCurrent(accountId, generation)) Result.success() else Result.failure()
            }
            is AppResult.Failure -> {
                val error = result.error
                val retry = error is AppError.Network && error.kind.transient &&
                    runAttemptCount < MAX_ATTEMPTS - 1
                if (retry) {
                    Result.retry()
                } else {
                    logger.error("Favorite sync terminated: $error")
                    Result.failure()
                }
            }
        }
    }

    private fun isCurrent(accountId: String, generation: Long): Boolean {
        val state = sessionRepository.sessionState.value as? SessionState.Authenticated
        return state?.accountId == accountId && state.generation == generation
    }

    companion object {
        const val KEY_ACCOUNT_ID = "accountId"
        const val KEY_GENERATION = "generation"
        private const val INVALID_GENERATION = -1L
        private const val MAX_ATTEMPTS = 5
        fun uniqueName(accountId: String) = "favorite-sync-$accountId"
    }
}
