package com.jasmine.domain.usecase

import com.jasmine.core.common.AppResult
import com.jasmine.domain.model.AppUpdateInfo
import com.jasmine.domain.repository.AppUpdateRepository
import javax.inject.Inject

/**
 * 查一次更新：版本号从安装包读，发布信息从仓库读。
 *
 * 版本号由这里统一取，界面就不用各自去问 PackageManager。
 */
class CheckForUpdateUseCase @Inject constructor(
    private val repository: AppUpdateRepository,
) {
    /** 已安装版本的版本名。 */
    fun currentVersionName(): String = repository.currentVersionName()

    suspend operator fun invoke(): AppResult<AppUpdateInfo> =
        repository.checkUpdate(currentVersionName = repository.currentVersionName())

    /**
     * 把找到的新版本下载到本地，返回文件路径。
     *
     * @param onProgress 已下载字节数与总字节数（总大小未知时为 null）。
     */
    suspend fun download(
        info: AppUpdateInfo,
        onProgress: (downloadedBytes: Long, totalBytes: Long?) -> Unit,
    ): AppResult<String> = repository.downloadApk(info = info, onProgress = onProgress)

    /** 安装流程接管后清掉缓存里的安装包。 */
    fun clearDownloadedApks() = repository.clearDownloadedApks()
}
