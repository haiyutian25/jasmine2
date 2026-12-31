package com.jasmine.domain.model

/** 由宿主传入的结构化数据。不要从聊天文字或附件显示名推断这些字段。 */
class ChatContextInput(
    val media: List<ChatMedia> = emptyList(),
    val pinInput: Boolean = false,
    val context: List<ChatContextEntry> = emptyList(),
) {
    val isEmpty: Boolean get() = !pinInput && media.isEmpty() && context.isEmpty()
}

enum class ChatContextKind { DEVELOPER, TOOL_OUTPUT, ADDITIONAL, INITIAL, PREFIX, AGENT, HOOK, RESIZE_NOTICE }

/** 关联标识用于更新实时上下文或标识独立工具结果。未指定的保留策略交给运行时。 */
class ChatContextEntry(
    val kind: ChatContextKind,
    val content: String,
    val key: String? = null,
    val retainAcrossWindows: Boolean? = null,
    val retainInChildren: Boolean? = null,
    val pending: Boolean = false,
    val media: List<ChatMedia> = emptyList(),
)

/** 附件保持出现顺序，允许在两段媒体之间插入文本。避免在日志中展开内容和文件标识。 */
sealed interface ChatMedia {
    class Text(val text: String) : ChatMedia

    class Image(
        val source: Source,
        val detail: String? = null,
        val width: Int? = null,
        val height: Int? = null,
    ) : ChatMedia

    class Audio(
        val source: Source,
        val durationMs: Long? = null,
        val transcript: String? = null,
    ) : ChatMedia

    sealed interface Source {
        class Url(val url: String) : Source
        class File(val id: String) : Source
    }
}
