package com.jasmine.data.repository

import androidx.work.BackoffPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.workDataOf
import com.jasmine.core.common.AppError
import com.jasmine.core.common.AppResult
import com.jasmine.core.common.AuthReason
import com.jasmine.core.common.safeCall
import com.jasmine.core.workmanager.connectedConstraints
import com.jasmine.data.local.LocalErrorMapper
import com.jasmine.data.worker.SyncFavoritesWorker
import com.jasmine.domain.model.SessionState
import com.jasmine.domain.repository.SessionRepository
import com.jasmine.domain.repository.SyncScheduler
import java.util.concurrent.TimeUnit
import javax.inject.Inject

class WorkManagerSyncScheduler @Inject constructor(
    private val workManager: WorkManager,
    private val sessionRepository: SessionRepository,
    private val localErrorMapper: LocalErrorMapper,
) : SyncScheduler {
    override fun scheduleFavoriteSync(): AppResult<Unit> {
        val session = sessionRepository.sessionState.value as? SessionState.Authenticated
            ?: return AppResult.Failure(AppError.Authentication(AuthReason.SESSION_EXPIRED))
        val request = OneTimeWorkRequestBuilder<SyncFavoritesWorker>()
            .setInputData(workDataOf(
                SyncFavoritesWorker.KEY_ACCOUNT_ID to session.accountId,
                SyncFavoritesWorker.KEY_GENERATION to session.generation,
            ))
            .setConstraints(connectedConstraints())
            .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 10, TimeUnit.SECONDS)
            .build()
        return safeCall(localErrorMapper::map) {
            workManager.enqueueUniqueWork(
                SyncFavoritesWorker.uniqueName(session.accountId),
                ExistingWorkPolicy.REPLACE,
                request,
            )
        }
    }
}
