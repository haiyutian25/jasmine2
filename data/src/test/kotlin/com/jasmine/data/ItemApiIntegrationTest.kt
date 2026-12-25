package com.jasmine.data

import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import com.jasmine.core.common.AppError
import com.jasmine.core.common.AppResult
import com.jasmine.core.common.NetworkKind
import com.jasmine.core.logger.Logger
import com.jasmine.data.remote.JsonPlaceholderItemApi
import com.jasmine.data.remote.RemoteErrorMapper
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class ItemApiIntegrationTest {
    private val server = MockWebServer()

    @Before
    fun startServer() {
        server.start()
    }

    @After
    fun stopServer() {
        server.close()
    }

    @Test
    fun fetchItemsParsesDtoAndHitsBusinessEndpoint() = runTest {
        server.enqueue(MockResponse.Builder().body("""[{"userId":1,"id":7,"title":"Title","body":"Body"}]""").build())
        val api = api()

        val result = api.fetchItems()
        val success = result as AppResult.Success
        assertEquals(7, success.data.single().id)
        assertEquals("Title", success.data.single().title)
        assertEquals("/posts", server.takeRequest().target)
    }

    @Test
    fun rateLimitMapsToTransientNetworkError() = runTest {
        server.enqueue(MockResponse.Builder().code(429).build())
        val result = api().fetchItems()
        assertEquals(
            AppResult.Failure(AppError.Network(NetworkKind.RATE_LIMITED, 429)),
            result,
        )
    }

    private fun kotlinx.coroutines.test.TestScope.api(): JsonPlaceholderItemApi {
        val logger = object : Logger {
            override fun warn(message: String) = Unit
            override fun error(message: String, throwable: Throwable?) = Unit
        }
        return JsonPlaceholderItemApi(
            publicClient = OkHttpClient(),
            authenticatedClient = OkHttpClient(),
            baseUrl = server.url("/").toString(),
            ioDispatcher = StandardTestDispatcher(testScheduler),
            json = Json { ignoreUnknownKeys = true },
            errorMapper = RemoteErrorMapper(logger),
        )
    }
}
