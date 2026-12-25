package com.jasmine.data.repository

import com.jasmine.core.common.AppResult
import com.jasmine.core.common.safeCall
import com.jasmine.data.local.ItemDao
import com.jasmine.data.local.LocalErrorMapper
import com.jasmine.data.local.OutboxDao
import com.jasmine.data.worker.SyncFavoritesWorker
import androidx.work.WorkManager
import javax.inject.Inject

class AccountCleanup @Inject constructor(
    private val workManager: WorkManager,
    private val itemDao: ItemDao,
    private val outboxDao: OutboxDao,
    private val localErrorMapper: LocalErrorMapper,
) {
    suspend fun clearAccount(accountId: String): AppResult<Unit> = safeCall(localErrorMapper::map) {
        workManager.cancelUniqueWork(SyncFavoritesWorker.uniqueName(accountId))
        outboxDao.deleteForAccount(accountId)
        itemDao.deleteItems(accountId)
    }
}
