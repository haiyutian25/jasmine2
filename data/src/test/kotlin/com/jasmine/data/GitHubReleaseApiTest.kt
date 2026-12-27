package com.jasmine.data

import com.jasmine.core.common.AppError
import com.jasmine.core.common.AppResult
import com.jasmine.core.common.NetworkKind
import com.jasmine.core.logger.Logger
import com.jasmine.data.remote.GitHubReleaseApiImpl
import com.jasmine.data.remote.GitHubReleaseEndpoints
import com.jasmine.data.remote.RemoteErrorMapper
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import java.time.Clock
import java.time.Instant
import java.time.ZoneId

/** GitHub Releases 的两个入口：正常解析、限流回退到信息流、仓库还没有发布。 */
class GitHubReleaseApiTest {
    private val server = MockWebServer()

    private class MutableClock(private var nowMillis: Long) : Clock() {
        override fun getZone(): ZoneId = ZoneId.of("UTC")
        override fun withZone(zone: ZoneId): Clock = this
        override fun instant(): Instant = Instant.ofEpochMilli(nowMillis)
        fun advanceTo(millis: Long) {
            nowMillis = millis
        }
    }

    @Before
    fun startServer() {
        server.start()
    }

    @After
    fun stopServer() {
        server.close()
    }

    private fun kotlinx.coroutines.test.TestScope.api(
        endpoints: GitHubReleaseEndpoints = GitHubReleaseEndpoints(
            apiUrl = server.url("/releases/latest").toString(),
            feedUrl = server.url("/releases.atom").toString(),
        ),
        clock: Clock = Clock.systemUTC(),
    ): GitHubReleaseApiImpl =
        GitHubReleaseApiImpl(
            client = OkHttpClient(),
            ioDispatcher = StandardTestDispatcher(testScheduler),
            endpoints = endpoints,
            json = Json { ignoreUnknownKeys = true },
            errorMapper = RemoteErrorMapper(object : Logger {
                override fun warn(message: String) = Unit
                override fun error(message: String, throwable: Throwable?) = Unit
            }),
            clock = clock,
        )

    private val releaseJson = """
        {
          "tag_name": "v1.2.0",
          "name": "1.2.0 更新",
          "body": "- 修好启动页配色",
          "html_url": "https://github.com/haiyutian25/jasmine2/releases/tag/v1.2.0",
          "published_at": "2026-12-06T10:00:00Z"
        }
    """.trimIndent()

    @Test
    fun latestReleaseIsParsedFromApi() = runTest {
        server.enqueue(MockResponse.Builder().body(releaseJson).build())

        val result = api().latestRelease("1.0.0")

        val release = (result as AppResult.Success).data
        assertEquals("v1.2.0", release?.tagName)
        assertEquals("1.2.0 更新", release?.title)
        assertEquals("- 修好启动页配色", release?.notes)
        assertTrue(release?.pageUrl?.endsWith("/releases/tag/v1.2.0") == true)
        // 请求带 User-Agent，GitHub 没有它直接 403
        assertEquals("Jasmine/1.0.0", server.takeRequest().headers["User-Agent"])
    }

    @Test
    fun apiSelectsExactAssetForFirstSupportedAbiAndTag() = runTest {
        server.enqueue(
            MockResponse.Builder()
                .body(
                    """
                    {
                      "tag_name": "v1.6.0",
                      "assets": [
                        {"name": "Jasmine-arm64-v1.5.0.apk", "browser_download_url": "old", "size": 1},
                        {"name": "Jasmine-arm64-v1.6.0-debug.apk", "browser_download_url": "debug", "size": 2},
                        {"name": "Jasmine-arm64-v1.6.0.apk", "browser_download_url": "arm64", "size": 3},
                        {"name": "Jasmine-x86-v1.6.0.apk", "browser_download_url": "x86", "size": 4}
                      ]
                    }
                    """.trimIndent(),
                )
                .build(),
        )

        val release = (
            api(
                endpoints = GitHubReleaseEndpoints(
                    apiUrl = server.url("/releases/latest").toString(),
                    feedUrl = server.url("/releases.atom").toString(),
                    supportedAbis = listOf("x86", "arm64-v8a"),
                ),
            ).latestRelease("1.0.0") as AppResult.Success
            ).data

        assertEquals("x86", release?.apkUrl)
        assertEquals(4L, release?.apkSizeBytes)
    }

    @Test
    fun rateLimitedApiFallsBackToFeed() = runTest {
        server.enqueue(MockResponse.Builder().code(403).build())
        server.enqueue(
            MockResponse.Builder()
                .body(
                    """
                    <feed>
                      <entry>
                        <link rel="alternate" href="https://github.com/haiyutian25/jasmine2/releases/tag/v1.3.0"/>
                      </entry>
                    </feed>
                    """.trimIndent(),
                )
                .build(),
        )

        val result = api().latestRelease("1.0.0")

        val release = (result as AppResult.Success).data
        assertEquals("v1.3.0", release?.tagName)
        // 信息流没有正文，说明留空
        assertEquals("", release?.notes)
    }

    @Test
    fun repositoryWithoutReleaseIsNotAnError() = runTest {
        server.enqueue(MockResponse.Builder().code(404).build())

        val result = api().latestRelease("1.0.0")

        assertTrue(result is AppResult.Success)
        assertNull((result as AppResult.Success).data)
    }

    @Test
    fun serverErrorIsReportedNotSwallowed() = runTest {
        server.enqueue(MockResponse.Builder().code(500).build())

        val result = api().latestRelease("1.0.0")

        assertEquals(
            AppResult.Failure(AppError.Network(NetworkKind.SERVER_ERROR, 500)),
            result,
        )
    }

    // ---- 抗限流的三层退让 ----

    @Test
    fun firstCallSendsNoConditionalHeaderButStoresTheEtag() = runTest {
        server.enqueue(
            MockResponse.Builder()
                .body(releaseJson)
                .addHeader("ETag", "\"abc123\"")
                .build(),
        )

        api().latestRelease("1.0.0")

        // 第一次没有缓存，不该带 If-None-Match
        assertEquals(null, server.takeRequest().headers["If-None-Match"])
    }

    @Test
    fun etagIsSentBackAndNotModifiedReusesTheCache() = runTest {
        server.enqueue(
            MockResponse.Builder()
                .body(releaseJson)
                .addHeader("ETag", "\"abc123\"")
                .build(),
        )
        server.enqueue(MockResponse.Builder().code(304).build())
        val api = api()

        api.latestRelease("1.0.0")
        val second = api.latestRelease("1.0.0")
        server.takeRequest()
        val conditional = server.takeRequest()

        // 第二次带 If-None-Match，回了 304 仍然拿得到版本，且这次不计配额
        assertEquals("\"abc123\"", conditional.headers["If-None-Match"])
        assertEquals("v1.2.0", (second as AppResult.Success).data?.tagName)
    }

    @Test
    fun exhaustedQuotaSkipsTheApiUntilReset() = runTest {
        // 第一次：配额用完，头部说重置时间在很久以后
        server.enqueue(
            MockResponse.Builder()
                .code(403)
                .addHeader("X-RateLimit-Remaining", "0")
                .addHeader("X-RateLimit-Reset", "9999999999")
                .build(),
        )
        server.enqueue(
            MockResponse.Builder()
                .body(
                    """
                    <feed><entry>
                      <link rel="alternate" href="https://github.com/haiyutian25/jasmine2/releases/tag/v1.4.0"/>
                    </entry></feed>
                    """.trimIndent(),
                )
                .build(),
        )
        // 第二次：本该直接走信息流，不再碰 API
        server.enqueue(
            MockResponse.Builder()
                .body(
                    """
                    <feed><entry>
                      <link rel="alternate" href="https://github.com/haiyutian25/jasmine2/releases/tag/v1.4.0"/>
                    </entry></feed>
                    """.trimIndent(),
                )
                .build(),
        )
        val api = api()

        api.latestRelease("1.0.0")
        val second = api.latestRelease("1.0.0")

        assertEquals("v1.4.0", (second as AppResult.Success).data?.tagName)
        // 请求顺序：API(403) → feed → feed，第二次没有再去撞 API
        assertEquals(3, server.requestCount)
        server.takeRequest()
        server.takeRequest()
        assertEquals("/releases.atom", server.takeRequest().target)
    }

    @Test
    fun apiIsRetriedAfterInjectedRateLimitResetTime() = runTest {
        val clock = MutableClock(1_000)
        server.enqueue(
            MockResponse.Builder()
                .code(403)
                .addHeader("X-RateLimit-Remaining", "0")
                .addHeader("X-RateLimit-Reset", "2")
                .build(),
        )
        server.enqueue(
            MockResponse.Builder()
                .body("""<feed><entry><link rel="alternate" href="https://github.com/haiyutian25/jasmine2/releases/tag/v1.7.0"/></entry></feed>""")
                .build(),
        )
        server.enqueue(MockResponse.Builder().body(releaseJson).build())
        val api = api(clock = clock)

        api.latestRelease("1.0.0")
        clock.advanceTo(2_000)
        val result = api.latestRelease("1.0.0")

        assertEquals("v1.2.0", (result as AppResult.Success).data?.tagName)
        assertEquals("/releases/latest", server.takeRequest().target)
        assertEquals("/releases.atom", server.takeRequest().target)
        assertEquals("/releases/latest", server.takeRequest().target)
    }

    @Test
    fun feedCarriesADerivableApkUrl() = runTest {
        server.enqueue(MockResponse.Builder().code(403).build())
        server.enqueue(
            MockResponse.Builder()
                .body(
                    """
                    <feed><entry>
                      <id>tag:github.com,2008:Repository/1/v1.5.0</id>
                      <link rel="alternate" href="https://github.com/haiyutian25/jasmine2/releases/tag/v1.5.0"/>
                      <title>Jasmine v1.5.0</title>
                      <content type="html">&lt;h2&gt;Jasmine v1.5.0&lt;/h2&gt;&lt;p&gt;相比 &lt;code&gt;v1.4.0&lt;/code&gt; 的改动&lt;/p&gt;&lt;ul&gt;&lt;li&gt;feat: 新增关于页&lt;/li&gt;&lt;li&gt;fix: 下载报错&lt;/li&gt;&lt;/ul&gt;</content>
                    </entry></feed>
                    """.trimIndent(),
                )
                .build(),
        )

        val release = (api().latestRelease("1.0.0") as AppResult.Success).data

        // 走 feed 也拿得到安装包：按发布工作流的固定命名拼出来
        assertEquals(
            "https://github.com/haiyutian25/jasmine2/releases/download/v1.5.0/Jasmine-arm64-v1.5.0.apk",
            release?.apkUrl,
        )
    }

    @Test
    fun feedDerivesAssetForNonArm64Device() = runTest {
        server.enqueue(MockResponse.Builder().code(403).build())
        server.enqueue(
            MockResponse.Builder()
                .body(
                    """<feed><entry><link rel="alternate" href="https://github.com/haiyutian25/jasmine2/releases/tag/v1.8.0"/></entry></feed>""",
                )
                .build(),
        )

        val release = (
            api(
                endpoints = GitHubReleaseEndpoints(
                    apiUrl = server.url("/releases/latest").toString(),
                    feedUrl = server.url("/releases.atom").toString(),
                    supportedAbis = listOf("x86_64"),
                ),
            ).latestRelease("1.0.0") as AppResult.Success
            ).data

        assertEquals(
            "https://github.com/haiyutian25/jasmine2/releases/download/v1.8.0/Jasmine-x86_64-v1.8.0.apk",
            release?.apkUrl,
        )
    }

    @Test
    fun feedUsesTheRealEntryIdFormat() = runTest {
        // 真实 GitHub 信息流的 id 是 tag:github.com,2008:Repository/<id>/v1.0.3
        server.enqueue(MockResponse.Builder().code(403).build())
        server.enqueue(
            MockResponse.Builder()
                .body(
                    """
                    <feed><entry>
                      <id>tag:github.com,2008:Repository/1484574921/v1.0.3</id>
                      <link rel="alternate" type="text/html" href="https://github.com/haiyutian25/jasmine2/releases/tag/v1.0.3"/>
                      <title>Jasmine v1.0.3</title>
                      <content type="html">&lt;h2&gt;Jasmine v1.0.3&lt;/h2&gt;&lt;p&gt;相比 &lt;code&gt;v1.0.2&lt;/code&gt; 的改动&lt;/p&gt;</content>
                    </entry></feed>
                    """.trimIndent(),
                )
                .build(),
        )

        val release = (api().latestRelease("1.0.2") as AppResult.Success).data

        assertEquals("v1.0.3", release?.tagName)
        assertEquals("Jasmine v1.0.3", release?.title)
        assertTrue(release?.notes.orEmpty().contains("相比 v1.0.2 的改动"))
    }

    @Test
    fun feedReleaseNotesArePlainText() = runTest {
        server.enqueue(MockResponse.Builder().code(403).build())
        server.enqueue(
            MockResponse.Builder()
                .body(
                    """
                    <feed><entry>
                      <id>tag:github.com,2008:Repository/1/v1.5.0</id>
                      <link rel="alternate" href="https://github.com/haiyutian25/jasmine2/releases/tag/v1.5.0"/>
                      <title>Jasmine v1.5.0</title>
                      <content type="html">&lt;h2&gt;Jasmine v1.5.0&lt;/h2&gt;&lt;p&gt;相比 &lt;code&gt;v1.4.0&lt;/code&gt; 的改动&lt;/p&gt;&lt;ul&gt;&lt;li&gt;feat: 新增关于页&lt;/li&gt;&lt;li&gt;fix: 下载报错&lt;/li&gt;&lt;/ul&gt;&lt;hr /&gt;&lt;p&gt;&lt;strong&gt;SHA-256&lt;/strong&gt;&lt;/p&gt;&lt;pre&gt;&lt;code&gt;397ed16695d0e2fef90ffe8af5abbcbc1b72665ebf0d9365be26b45d87f40014  output/Jasmine-arm64-v1.5.0.apk&lt;/code&gt;&lt;/pre&gt;</content>
                    </entry></feed>
                    """.trimIndent(),
                )
                .build(),
        )

        val release = (api().latestRelease("1.0.0") as AppResult.Success).data

        // 信息流里的正文不再是空的：标签剥掉、实体解码、每条形一行
        val notes = release?.notes.orEmpty()
        assertTrue(notes.contains("新增关于页"))
        assertTrue(notes.contains("下载报错"))
        assertTrue(notes.contains("相比 v1.4.0 的改动"))
        assertTrue("should not keep html tags", !notes.contains("<li>"))
        // 末尾的校验和段落属于网页上的核对信息，界面上不显示
        assertTrue("should drop checksum section", !notes.contains("SHA-256"))
        assertTrue("should drop checksum value", !notes.contains("397ed16695d0e2fe"))
        assertEquals("Jasmine v1.5.0", release?.title)
        assertEquals("v1.5.0", release?.tagName)
    }
}
