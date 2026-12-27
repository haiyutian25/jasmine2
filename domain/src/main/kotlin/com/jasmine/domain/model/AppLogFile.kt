package com.jasmine.domain.model

/** 运行日志文件的类型。 */
enum class AppLogKind {
    /** 可直接阅读的文本日志。 */
    TEXT,

    /** BqLog 压缩日志，需要解码后阅读。 */
    COMPRESSED,
}

/**
 * 一个本地运行日志文件。
 *
 * @property name 文件名。
 * @property kind 日志类型。
 * @property sizeBytes 文件字节数。
 * @property modifiedAt 最后修改时间（epoch 毫秒）。
 */
data class AppLogFile(
    val name: String,
    val kind: AppLogKind,
    val sizeBytes: Long,
    val modifiedAt: Long,
)
