package com.jasmine.domain.model

/**
 * 一次「检查更新」读到的东西：装的是什么、最新发布的是什么、差多少。
 *
 * 只保留界面会用的字段，GitHub 发布响应里的其它内容不往上层传。
 *
 * @property currentVersion 已安装版本的版本名。
 * @property latestVersion 最新发布的版本号（去掉 tag 前面的 v）。
 * @property releaseTitle 这次发布的标题。
 * @property releaseNotes 发布说明正文。
 * @property releaseUrl 发布页地址，用来在浏览器里打开。
 * @property apkUrl 这条发布附带的安装包地址；没有附 APK（例如只有源码）时为 null。
 * @property apkSizeBytes 安装包大小，发布页给出时才有。
 * @property apkSha256 安装包校验值，发布页给出时才有。
 * @property publishedAt 发布时间，原样保留 GitHub 的字符串。
 */
data class AppUpdateInfo(
    val currentVersion: String,
    val latestVersion: String,
    val releaseTitle: String,
    val releaseNotes: String,
    val releaseUrl: String,
    val apkUrl: String? = null,
    val apkSizeBytes: Long? = null,
    val apkSha256: String? = null,
    val publishedAt: String = "",
) {
    /** [latestVersion] 是否比 [currentVersion] 新。 */
    val hasUpdate: Boolean = isNewerSemanticVersion(latestVersion, currentVersion)

    /** 能不能在应用内直接下载安装：发布里得带 APK。 */
    val canInstallInApp: Boolean get() = !apkUrl.isNullOrBlank()
}
