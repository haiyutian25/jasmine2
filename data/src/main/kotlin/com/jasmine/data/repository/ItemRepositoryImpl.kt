package com.jasmine.data.repository

import com.jasmine.core.common.AppError
import com.jasmine.core.common.AppResult
import com.jasmine.core.common.AuthReason
import com.jasmine.core.common.asAppResult
import com.jasmine.core.common.safeCall
import com.jasmine.data.local.FavoriteOutboxEntity
import com.jasmine.data.local.ItemDao
import com.jasmine.data.local.ItemEntity
import com.jasmine.data.local.LocalErrorMapper
import com.jasmine.data.local.OutboxDao
import com.jasmine.data.remote.ItemApi
import com.jasmine.domain.model.Item
import com.jasmine.domain.model.SessionState
import com.jasmine.domain.repository.ItemRepository
import com.jasmine.domain.repository.SessionRepository
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import java.util.UUID
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class ItemRepositoryImpl @Inject constructor(
    private val itemApi: ItemApi,
    private val itemDao: ItemDao,
    private val outboxDao: OutboxDao,
    private val sessionRepository: SessionRepository,
    private val localErrorMapper: LocalErrorMapper,
) : ItemRepository {
    @OptIn(ExperimentalCoroutinesApi::class)
    override fun observeItems(): Flow<AppResult<List<Item>>> =
        sessionRepository.sessionState.flatMapLatest { state ->
            if (state is SessionState.Authenticated) {
                itemDao.observeItems(state.accountId).map { entities -> entities.map(ItemEntity::toDomain) }
            } else {
                flowOf(emptyList())
            }
        }.asAppResult(localErrorMapper::map)

    override suspend fun refreshItems(): AppResult<Unit> {
        val session = authenticatedSession() ?: return sessionExpired()
        return when (val remote = itemApi.fetchItems()) {
            is AppResult.Failure -> remote
            is AppResult.Success -> {
                if (!isCurrent(session)) return sessionExpired()
                when (val local = safeCall(localErrorMapper::map) { itemDao.itemsForAccount(session.accountId) }) {
                    is AppResult.Failure -> local
                    is AppResult.Success -> {
                        val favorites = local.data.associate { it.id to it.isFavorite }
                        val entities = remote.data.map { dto ->
                            ItemEntity(
                                accountId = session.accountId,
                                id = dto.id,
                                title = dto.title,
                                body = dto.body,
                                isFavorite = favorites[dto.id] == true,
                            )
                        }
                        if (!isCurrent(session)) return sessionExpired()
                        safeCall(localErrorMapper::map) { itemDao.replaceItems(session.accountId, entities) }
                    }
                }
            }
        }
    }

    override suspend fun setFavorite(itemId: Long, favorite: Boolean): AppResult<Unit> {
        val session = authenticatedSession() ?: return sessionExpired()
        val outbox = FavoriteOutboxEntity(
            idempotencyKey = UUID.randomUUID().toString(),
            accountId = session.accountId,
            generation = session.generation,
            itemId = itemId,
            favorite = favorite,
        )
        return safeCall(localErrorMapper::map) {
            itemDao.setFavoriteAndEnqueue(session.accountId, itemId, favorite, outbox)
        }
    }

    override suspend fun syncPending(accountId: String, generation: Long): AppResult<Unit> {
        val session = authenticatedSession() ?: return sessionExpired()
        if (session.accountId != accountId || session.generation != generation) return sessionExpired()
        val pending = when (val result = safeCall(localErrorMapper::map) {
            outboxDao.pending(accountId, generation)
        }) {
            is AppResult.Failure -> return result
            is AppResult.Success -> result.data
        }

        pending.forEach { outbox ->
            if (!isCurrent(session)) return sessionExpired()
            when (val upload = itemApi.updateFavorite(outbox.itemId, outbox.favorite, outbox.idempotencyKey)) {
                is AppResult.Failure -> return upload
                is AppResult.Success -> Unit
            }
            if (!isCurrent(session)) return sessionExpired()
            when (val delete = safeCall(localErrorMapper::map) {
                outboxDao.markSynced(outbox.idempotencyKey)
            }) {
                is AppResult.Failure -> return delete
                is AppResult.Success -> Unit
            }
        }
        return AppResult.Success(Unit)
    }

    private fun authenticatedSession(): SessionState.Authenticated? =
        sessionRepository.sessionState.value as? SessionState.Authenticated

    private fun isCurrent(session: SessionState.Authenticated): Boolean {
        val current = authenticatedSession()
        return current?.accountId == session.accountId && current.generation == session.generation
    }

    private fun sessionExpired() = AppResult.Failure(AppError.Authentication(AuthReason.SESSION_EXPIRED))
}

private fun ItemEntity.toDomain() = Item(id, title, body, isFavorite)
