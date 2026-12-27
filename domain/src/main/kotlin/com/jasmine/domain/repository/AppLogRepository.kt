package com.jasmine.domain.repository

import com.jasmine.core.common.AppResult
import com.jasmine.domain.model.AppLogFile

/**
 * 运行日志：BqLog 落盘文件的列表与导出。
 */
interface AppLogRepository {
    /** 当前日志引擎信息（例如 BqLog 版本与恢复能力）。 */
    fun engineInfo(): String

    /** 读取 BqLog 生成的日志文件，按修改时间倒序。 */
    fun listLogFiles(): List<AppLogFile>

    /**
     * 把全部运行日志合并导出成可读文本到手机下载目录。
     * 压缩日志会先解码再合并；成功时返回导出的文件名。
     */
    suspend fun exportLogs(): AppResult<String>
}
