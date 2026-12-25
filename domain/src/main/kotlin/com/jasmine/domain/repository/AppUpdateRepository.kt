package com.jasmine.domain.repository

import com.jasmine.core.common.AppResult
import com.jasmine.domain.model.AppUpdateInfo

/**
 * 去 GitHub Releases 上看有没有比装的新版本，并把新版本的安装包取下来。
 *
 * 接口放在领域层，界面只要「有没有更新」「下好了没有」，不需要知道发布是从哪个接口读的。
 */
interface AppUpdateRepository {
    /** 安装包当前的版本名，例如 `1.0.0`；读不到时返回空串。 */
    fun currentVersionName(): String

    /**
     * 问发布页有没有比 [currentVersionName] 更新的版本。
     *
     * 仓库还没有任何发布时返回 [AppUpdateInfo]，其 `latestVersion` 等于当前版本，
     * 也就是「已是最新」，而不是一次失败。
     */
    suspend fun checkUpdate(currentVersionName: String): AppResult<AppUpdateInfo>

    /**
     * 把 [info] 的安装包下载到应用的缓存目录，返回本地路径。
     *
     * 有校验值时校验，大小对不上也算失败——半截的包交给安装器只会报一个看不懂的错。
     *
     * @param onProgress 已下载字节数与总字节数（总大小未知时为 null）。
     */
    suspend fun downloadApk(
        info: AppUpdateInfo,
        onProgress: (downloadedBytes: Long, totalBytes: Long?) -> Unit,
    ): AppResult<String>

    /**
     * 清掉下过的安装包。
     *
     * 安装流程接管之后调用：部分机型不会自己清理缓存里那份，留着只会一直占空间。
     */
    fun clearDownloadedApks()
}