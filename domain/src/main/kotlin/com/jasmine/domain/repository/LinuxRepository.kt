package com.jasmine.domain.repository

data class LinuxStatus(val architecture: String, val installed: Boolean, val enabled: Boolean)

data class LinuxResult(val exitCode: Int, val output: String)

/** 本机命令与 AI 使用同一环境。打开 AI 入口不等于授权执行命令。 */
interface LinuxRepository {
    suspend fun status(): LinuxStatus
    suspend fun install(): LinuxResult
    suspend fun enableForChat(enabled: Boolean)
    suspend fun run(command: String): LinuxResult
}
