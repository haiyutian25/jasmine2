package com.jasmine.data.remote

import com.jasmine.core.common.AppError
import com.jasmine.core.common.AppResult
import com.jasmine.core.common.IoDispatcher
import com.jasmine.core.common.NetworkKind
import com.jasmine.core.common.safeCall
import com.jasmine.core.network.auth.PublicClient
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import java.time.Clock
import javax.inject.Inject

/** 一条 GitHub 发布里界面用得上的部分。 */
data class RemoteRelease(
    val tagName: String,
    val title: String,
    val notes: String,
    val pageUrl: String,
    val apkUrl: String? = null,
    val apkSizeBytes: Long? = null,
    val apkSha256: String? = null,
    val publishedAt: String = "",
)

/**
 * GitHub Releases 的入口，带三层抗限流。
 *
 * 未认证调 API 每小时只有 60 次（按 IP 计），一部手机在同一个出口下很容易烧完。这里依次退让：
 * 1. 发条件请求（`If-None-Match`）：内容没变时回 304，GitHub 明确说明 304 **不计入配额**；
 * 2. 配额耗尽（`X-RateLimit-Remaining: 0`）后，到 `X-RateLimit-Reset` 之前不再碰 API；
 * 3. 期间改读不计数的 `.atom` 信息流，403 / 429 也走这条路。
 *
 * 两个地址做成参数，测试里可以指向 MockWebServer。
 */
data class GitHubReleaseEndpoints(
    val apiUrl: String = "https://api.github.com/repos/haiyutian25/jasmine2/releases/latest",
    val feedUrl: String = "https://github.com/haiyutian25/jasmine2/releases.atom",
    /** 仓库地址：配额耗尽时用它按固定资产名拼出安装包地址。 */
    val repoUrl: String = "https://github.com/haiyutian25/jasmine2",
    /** 发布产物的命名前缀，资产名是 `<前缀><tag>.apk`，与发布工作流一致。 */
    val apkAssetPrefix: String = "Jasmine-arm64-",
    /** 设备支持的 ABI，按系统优先级排列。 */
    val supportedAbis: List<String> = listOf("arm64-v8a"),
)

interface GitHubReleaseApi {
    /** 最新发布；仓库还没有发布过任何版本时返回 null。 */
    suspend fun latestRelease(currentVersion: String): AppResult<RemoteRelease?>
}

/** 发布附带的一个安装包。 */
data class RemoteApk(
    val url: String,
    val sizeBytes: Long?,
    val sha256: String?,
)

class GitHubReleaseApiImpl @Inject constructor(
    @PublicClient private val client: OkHttpClient,
    @IoDispatcher private val ioDispatcher: CoroutineDispatcher,
    private val endpoints: GitHubReleaseEndpoints,
    private val json: Json,
    private val errorMapper: RemoteErrorMapper,
    private val clock: Clock = Clock.systemUTC(),
) : GitHubReleaseApi {

    /** 上一次成功读到的发布与它的 ETag，用来发条件请求。 */
    @Volatile
    private var cached: CachedRelease? = null

    /** 配额耗尽后的静默期（毫秒时间戳），期间只读信息流。 */
    @Volatile
    private var apiBlockedUntilMillis: Long = 0L

    override suspend fun latestRelease(currentVersion: String): AppResult<RemoteRelease?> =
        withContext(ioDispatcher) {
            // 1. 配额还没恢复：直接走不计数的信息流
            if (clock.millis() < apiBlockedUntilMillis) {
                return@withContext fetchFromFeed(currentVersion)
            }

            when (val direct = fetchFromApi(currentVersion)) {
                is AppResult.Success -> direct
                is AppResult.Failure ->
                    // 2. 被限流了：记下恢复时间，这一次改读信息流
                    if (direct.error.isRateLimited()) {
                        fetchFromFeed(currentVersion)
                    } else {
                        direct
                    }
            }
        }

    /** 走正式接口：带发布说明、发布页与安装包信息；有 ETag 就发条件请求。 */
    private fun fetchFromApi(currentVersion: String): AppResult<RemoteRelease?> =
        safeCall(errorMapper::map) {
            val builder = Request.Builder()
                .url(endpoints.apiUrl)
                .header("Accept", "application/vnd.github+json")
                .header("User-Agent", userAgent(currentVersion))
                .get()
            cached?.etag?.let { builder.header("If-None-Match", it) }

            client.newCall(builder.build()).execute().use { response ->
                rememberRateLimit(response)

                // 304：内容没变，GitHub 不计这次配额，直接用缓存
                if (response.code == HTTP_NOT_MODIFIED) {
                    return@safeCall cached?.release
                        ?: throw IllegalStateException("304 但没有可用的缓存")
                }
                // 仓库还没有发布：不是错误，按「已是最新」处理
                if (response.code == HTTP_NOT_FOUND) return@safeCall null
                if (!response.isSuccessful) throw HttpStatusException(response.code)

                val release = json.parseToJsonElement(response.body.string()).jsonObject
                val tag = release["tag_name"]?.jsonPrimitive?.contentOrNull.orEmpty()
                val apk = release["assets"].asApkAsset(tag)
                val parsed = RemoteRelease(
                    tagName = tag,
                    title = release["name"]?.jsonPrimitive?.contentOrNull
                        ?.takeIf { it.isNotBlank() }
                        ?: tag,
                    notes = release["body"]?.jsonPrimitive?.contentOrNull.orEmpty(),
                    pageUrl = release["html_url"]?.jsonPrimitive?.contentOrNull.orEmpty(),
                    apkUrl = apk?.url,
                    apkSizeBytes = apk?.sizeBytes,
                    apkSha256 = apk?.sha256,
                    publishedAt = release["published_at"]?.jsonPrimitive?.contentOrNull.orEmpty(),
                )
                cached = CachedRelease(release = parsed, etag = response.header("ETag"))
                parsed
            }
        }

    /** GitHub 的 reset 是 Unix 秒。限流或配额耗尽且缺少有效时间时使用本地退避。 */
    private fun rememberRateLimit(response: okhttp3.Response) {
        val limited = response.code == 403 || response.code == 429
        val exhausted = response.header("X-RateLimit-Remaining")?.toIntOrNull() == 0
        if (!limited && !exhausted) return
        val now = clock.millis()
        val resetSeconds = response.header("X-RateLimit-Reset")?.toLongOrNull()
            ?.takeIf { it in 0..Long.MAX_VALUE / 1_000 }
            ?.times(1_000)
            ?.takeIf { it > now }
        apiBlockedUntilMillis = when {
            resetSeconds != null -> resetSeconds
            limited || exhausted -> now + BLIND_BACKOFF_MILLIS
            else -> 0L
        }
    }

    /** 严格匹配本次发布的应用名、ABI 和 tag，避免下载其他架构、旧版或调试包。 */
    private fun JsonElement?.asApkAsset(tag: String): RemoteApk? {
        val assets = this as? JsonArray ?: return null
        if (tag.isBlank()) return null
        val byName = assets.filterIsInstance<JsonObject>().associateBy {
            (it["name"] as? JsonPrimitive)?.contentOrNull?.lowercase()
        }
        val prefixes = preferredApkPrefixes()
        for (prefix in prefixes) {
            val fields = byName["$prefix$tag.apk".lowercase()] ?: continue
            val url = fields["browser_download_url"]?.jsonPrimitive?.contentOrNull
                ?.takeIf { it.isNotBlank() } ?: continue
            return RemoteApk(
                url = url,
                sizeBytes = fields["size"]?.jsonPrimitive?.longOrNull,
                sha256 = fields["digest"]?.jsonPrimitive?.contentOrNull
                    ?.takeIf { it.startsWith("sha256:", ignoreCase = true) }
                    ?.substringAfter(':'),
            )
        }
        return null
    }

    /** 设备 ABI 的优先顺序与系统报告顺序一致，最后才接受 universal 包。 */
    private fun preferredApkPrefixes(): List<String> = buildList {
        endpoints.supportedAbis.forEach { abi ->
            when (abi) {
                "arm64-v8a" -> {
                    endpoints.apkAssetPrefix
                        .takeIf { it.isNotBlank() }
                        ?.let(::add)
                    add("Jasmine-arm64-v8a-")
                }
                "armeabi-v7a" -> {
                    add("Jasmine-armv7-")
                    add("Jasmine-armeabi-v7a-")
                }
                "x86", "x86_64" -> add("Jasmine-$abi-")
            }
        }
        add("Jasmine-universal-")
    }.distinct()

    /**
     * 走信息流：tag、发布页、以及正文都在里面。
     *
     * `.atom` 的 `content` 是转义过的 HTML（发布说明原文），所以这里剥掉标签按纯文本给出——
     * 界面上那一块本来就是按纯文本渲染的。安装包地址按发布工作流的固定命名拼出来
     * （tag 形如 `v1.0.1`），读不到校验值就只核大小，仍然能在应用内下载安装。
     */
    private fun fetchFromFeed(currentVersion: String): AppResult<RemoteRelease?> =
        safeCall(errorMapper::map) {
            val request = Request.Builder()
                .url(endpoints.feedUrl)
                .header("User-Agent", userAgent(currentVersion))
                .get()
                .build()
            client.newCall(request).execute().use { response ->
                if (!response.isSuccessful) throw HttpStatusException(response.code)

                val feed = response.body.string()
                val entry = FEED_ENTRY.find(feed)?.groupValues?.getOrNull(1)
                    ?: throw IllegalStateException("GitHub 发布信息流里没有 entry")
                val tag = FEED_ENTRY_ID.find(entry)?.groupValues?.getOrNull(1)
                    ?: FEED_RELEASE_LINK.find(entry)?.groupValues?.getOrNull(1)
                        ?.substringAfter("/releases/tag/")
                    ?: throw IllegalStateException("GitHub 发布信息流里没有发布编号")

                val content = FEED_CONTENT.find(entry)?.groupValues?.getOrNull(1).orEmpty()
                RemoteRelease(
                    tagName = tag,
                    title = FEED_TITLE.find(entry)?.groupValues?.getOrNull(1)?.trim()
                        ?.takeIf { it.isNotBlank() }
                        ?: tag,
                    notes = content.toPlainText(),
                    pageUrl = "${endpoints.repoUrl}/releases/tag/$tag",
                    // Atom 没有资产列表，按设备 ABI 推导发布工作流约定的包名。
                    apkUrl = preferredApkPrefixes().firstOrNull()?.let { prefix ->
                        "${endpoints.repoUrl}/releases/download/$tag/$prefix$tag.apk"
                    },
                )
            }
        }

    /**
     * 把 Atom 里那段 HTML 变成能直接读的纯文本。
     *
     * 必须先解码实体再剥标签：信息流里的正文是 `&lt;h2&gt;` 这种转义形式，
     * 顺序反过来就剥不到标签，会在界面上露出 `<h2>` 字样。
     * 只做四件事：实体解码、块级标签换成换行、其余标签去掉、切掉末尾的校验和。
     */
    private fun String.toPlainText(): String {
        if (isBlank()) return ""
        return replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&amp;", "&")
            .replace(BR_TAG, "\n")
            .replace(BLOCK_END_TAG, "\n")
            .replace(ANY_TAG, "")
            .replace(BLANK_LINES, "\n\n")
            .withoutChecksum()
            .trim()
    }

    /**
     * 切掉正文末尾的校验和段落。
     *
     * 发布工作流会把 `SHA-256` 小标题和摘要附在正文最后，方便在网页上核对安装包；
     * 手机上那一长串哈希既读不了也复制不走，所以从这里整段截掉，说明只留改了什么。
     */
    private fun String.withoutChecksum(): String {
        val start = CHECKSUM_SECTION.find(this)?.range?.first ?: return this
        return substring(0, start)
    }

    private fun userAgent(currentVersion: String): String =
        "$USER_AGENT_PREFIX${currentVersion.ifBlank { "unknown" }}"

    /** 403 与 429 都当成「被限流」：两者都可能只是这一次请求太密。 */
    private fun AppError.isRateLimited(): Boolean = when (this) {
        is AppError.Permission -> true
        is AppError.Network -> kind == NetworkKind.RATE_LIMITED
        else -> false
    }

    /** 一次成功读到的发布，连同 ETag。 */
    private data class CachedRelease(
        val release: RemoteRelease?,
        val etag: String?,
    )

    private companion object {
        const val HTTP_NOT_MODIFIED = 304
        const val HTTP_NOT_FOUND = 404
        const val USER_AGENT_PREFIX = "Jasmine/"

        /** 被限流但服务端没给重置时间时的保守静默时长。 */
        const val BLIND_BACKOFF_MILLIS = 10 * 60_000L

        val RELEASE_TAG_LINK = Regex("<link[^>]+href=\"([^\"]+/releases/tag/[^\"]+)\"")

        // Atom 信息流的结构：取第一条 entry，再从里面取编号、标题与正文
        val FEED_ENTRY = Regex("<entry>(.*?)</entry>", RegexOption.DOT_MATCHES_ALL)
        // 真实格式是 tag:github.com,2008:Repository/1484574921/v1.0.3；也兼容 .../releases/tag/v1.0.3
        val FEED_ENTRY_ID = Regex("<id>[^<]*[/:,](v[0-9][^<]*)</id>")
        val FEED_RELEASE_LINK = Regex("<link[^>]+href=\"([^\"]+/releases/tag/[^\"]+)\"")
        val FEED_TITLE = Regex("<title>(.*?)</title>", RegexOption.DOT_MATCHES_ALL)
        val FEED_CONTENT = Regex(
            "<content[^>]*>(.*?)</content>",
            setOf(RegexOption.DOT_MATCHES_ALL),
        )

        // 纯文本化用：换行标签、块级标签结尾、其余标签、连续空行
        val BR_TAG = Regex("<br\\s*/?>", RegexOption.IGNORE_CASE)
        val BLOCK_END_TAG = Regex("</(p|li|h\\d|div|tr)>", RegexOption.IGNORE_CASE)
        val ANY_TAG = Regex("<[^>]+>")
        val BLANK_LINES = Regex("\n{3,}")

        // 正文末尾的校验和段落：单独一行的 SHA-256 小标题，连同后面的摘要一起切掉
        val CHECKSUM_SECTION = Regex(
            "^\\s*\\**\\s*SHA-256\\s*\\**\\s*$",
            setOf(RegexOption.MULTILINE, RegexOption.IGNORE_CASE),
        )
    }
}
