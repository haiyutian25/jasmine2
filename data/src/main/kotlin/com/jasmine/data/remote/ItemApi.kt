package com.jasmine.data.remote

import com.jasmine.core.common.AppResult
import com.jasmine.core.common.IoDispatcher
import com.jasmine.core.common.safeCall
import com.jasmine.core.network.auth.AuthenticatedClient
import com.jasmine.core.network.auth.PublicClient
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import javax.inject.Inject
import javax.inject.Qualifier

@Qualifier
@Retention(AnnotationRetention.BINARY)
annotation class ItemBaseUrl

interface ItemApi {
    suspend fun fetchItems(): AppResult<List<ItemDto>>
    suspend fun updateFavorite(itemId: Long, favorite: Boolean, idempotencyKey: String): AppResult<Unit>
}

class JsonPlaceholderItemApi @Inject constructor(
    @PublicClient private val publicClient: OkHttpClient,
    @AuthenticatedClient private val authenticatedClient: OkHttpClient,
    @ItemBaseUrl private val baseUrl: String,
    @IoDispatcher private val ioDispatcher: CoroutineDispatcher,
    private val json: Json,
    private val errorMapper: RemoteErrorMapper,
) : ItemApi {
    override suspend fun fetchItems(): AppResult<List<ItemDto>> = withContext(ioDispatcher) {
        safeCall(errorMapper::map) {
            val request = Request.Builder().url("${baseUrl}posts").build()
            publicClient.newCall(request).execute().use { response ->
                if (!response.isSuccessful) throw HttpStatusException(response.code)
                json.decodeFromString<List<ItemDto>>(response.body.string())
            }
        }
    }

    override suspend fun updateFavorite(
        itemId: Long,
        favorite: Boolean,
        idempotencyKey: String,
    ): AppResult<Unit> = withContext(ioDispatcher) {
        safeCall(errorMapper::map) {
            val body = json.encodeToString(FavoriteRequest(favorite))
                .toRequestBody("application/json".toMediaType())
            val request = Request.Builder()
                .url("${baseUrl}posts/$itemId")
                .header("Idempotency-Key", idempotencyKey)
                .patch(body)
                .build()
            authenticatedClient.newCall(request).execute().use { response ->
                if (!response.isSuccessful) throw HttpStatusException(response.code)
            }
        }
    }
}
