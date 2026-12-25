package com.jasmine.data.repository

import android.content.Context
import com.jasmine.core.common.AppError
import com.jasmine.core.common.AppResult
import com.jasmine.core.common.IoDispatcher
import com.jasmine.core.network.auth.PublicClient
import com.jasmine.data.remote.ApkDownloader
import com.jasmine.data.remote.GitHubReleaseApi
import com.jasmine.data.remote.RemoteRelease
import com.jasmine.data.remote.UpdateFiles
import com.jasmine.data.remote.toDownloadError
import com.jasmine.domain.model.AppUpdateInfo
import com.jasmine.domain.repository.AppUpdateRepository
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import java.io.File
import javax.inject.Inject
import javax.inject.Singleton

/**
 * 更新检查的数据层：版本号来自安装包，发布信息来自 GitHub Releases，安装包下到缓存目录。
 */
@Singleton
class AppUpdateRepositoryImpl @Inject constructor(
    @param:ApplicationContext private val context: Context,
    private val releaseApi: GitHubReleaseApi,
    @PublicClient private val client: OkHttpClient,
    @IoDispatcher private val ioDispatcher: CoroutineDispatcher,
) : AppUpdateRepository {

    /** 版本名读不到（极罕见的包信息异常）时返回空串，界面显示占位符。 */
    override fun currentVersionName(): String = try {
        context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty()
    } catch (error: Exception) {
        if (error is kotlinx.coroutines.CancellationException) throw error
        ""
    }

    override suspend fun checkUpdate(currentVersionName: String): AppResult<AppUpdateInfo> =
        when (val result = releaseApi.latestRelease(currentVersionName)) {
            is AppResult.Success -> AppResult.Success(result.data.toUpdateInfo(currentVersionName))
            is AppResult.Failure -> AppResult.Failure(result.error)
        }

    override suspend fun downloadApk(
        info: AppUpdateInfo,
        onProgress: (downloadedBytes: Long, totalBytes: Long?) -> Unit,
    ): AppResult<String> = withContext(ioDispatcher) {
        val url = info.apkUrl
            ?: return@withContext AppResult.Failure(AppError.Business(code = "UPDATE_APK_MISSING"))
        val fileName = "jasmine-${info.latestVersion}.apk"
        val result = ApkDownloader(
            client = client,
            directory = File(context.cacheDir, UPDATE_DIRECTORY),
            errorMapper = { error -> error.toDownloadError() },
        ).download(
            url = url,
            fileName = fileName,
            expectedSizeBytes = info.apkSizeBytes,
            expectedSha256 = info.apkSha256,
            onProgress = onProgress,
        )
        when (result) {
            is AppResult.Success -> AppResult.Success(result.data.absolutePath)
            is AppResult.Failure -> result
        }
    }

    override fun clearDownloadedApks() {
        UpdateFiles.clear(File(context.cacheDir, UPDATE_DIRECTORY))
    }

    /** 没有发布记录时把最新版本记成当前版本，界面就显示「已是最新」。 */
    private fun RemoteRelease?.toUpdateInfo(currentVersion: String): AppUpdateInfo {
        if (this == null) {
            return AppUpdateInfo(
                currentVersion = currentVersion,
                latestVersion = currentVersion,
                releaseTitle = "",
                releaseNotes = "",
                releaseUrl = "",
            )
        }
        val version = tagName.removePrefix("v").trim().ifBlank { currentVersion }
        return AppUpdateInfo(
            currentVersion = currentVersion,
            latestVersion = version,
            releaseTitle = title.ifBlank { tagName },
            releaseNotes = notes,
            releaseUrl = pageUrl,
            apkUrl = apkUrl,
            apkSizeBytes = apkSizeBytes,
            apkSha256 = apkSha256,
            publishedAt = publishedAt,
        )
    }

    private companion object {
        const val UPDATE_DIRECTORY = "updates"
    }
}
