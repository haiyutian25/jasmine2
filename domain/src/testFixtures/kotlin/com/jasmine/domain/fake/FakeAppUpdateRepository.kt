package com.jasmine.domain.fake

import com.jasmine.core.common.AppResult
import com.jasmine.domain.model.AppUpdateInfo
import com.jasmine.domain.repository.AppUpdateRepository

class FakeAppUpdateRepository(
    var currentVersion: String = "1.0.0",
    var result: AppResult<AppUpdateInfo> = AppResult.Success(
        AppUpdateInfo(
            currentVersion = "1.0.0",
            latestVersion = "1.0.0",
            releaseTitle = "",
            releaseNotes = "",
            releaseUrl = "",
        ),
    ),
    /** 下载结果；默认给一个固定路径，测试不用真写文件。 */
    var downloadResult: AppResult<String> = AppResult.Success("/cache/updates/jasmine.apk"),
) : AppUpdateRepository {
    var checks = 0
        private set

    /** 每次下载收到的进度回调，测试可以断言进度被转发了。 */
    var downloadProgress = mutableListOf<Pair<Long, Long?>>()

    var clearedApks = 0
        private set

    override fun currentVersionName(): String = currentVersion

    override fun clearDownloadedApks() {
        clearedApks++
    }

    override suspend fun checkUpdate(currentVersionName: String): AppResult<AppUpdateInfo> {
        checks++
        return result
    }

    override suspend fun downloadApk(
        info: AppUpdateInfo,
        onProgress: (downloadedBytes: Long, totalBytes: Long?) -> Unit,
    ): AppResult<String> {
        onProgress(512, 1024)
        downloadProgress += 512L to 1024L
        return downloadResult
    }

    fun updateAvailable(latest: String) {
        result = AppResult.Success(
            AppUpdateInfo(
                currentVersion = currentVersion,
                latestVersion = latest,
                releaseTitle = latest,
                releaseNotes = "",
                releaseUrl = "https://github.com/haiyutian25/jasmine2/releases/tag/$latest",
                apkUrl = "https://github.com/haiyutian25/jasmine2/releases/download/$latest/Jasmine-arm64-$latest.apk",
            ),
        )
    }
}
