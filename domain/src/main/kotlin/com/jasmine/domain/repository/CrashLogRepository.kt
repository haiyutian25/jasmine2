package com.jasmine.domain.repository

import com.jasmine.core.common.AppResult
import com.jasmine.domain.model.CrashReport

/**
 * 崩溃记录：未捕获异常的本地留存、读取与导出。
 *
 * 采集必须同步完成——崩溃后进程马上会被系统结束，异步任务来不及落盘。
 */
interface CrashLogRepository {
    /** 记录一次未捕获异常；任何失败都应静默，绝不能影响系统默认崩溃流程。 */
    fun captureCrash(thread: Thread, throwable: Throwable, logSnapshot: String = "")

    /** 读取全部崩溃记录，按发生时间倒序。 */
    fun listCrashes(): List<CrashReport>

    /** 把全部崩溃记录合并导出成文本文件到手机下载目录，成功时返回文件名。 */
    suspend fun exportCrashes(): AppResult<String>
}
