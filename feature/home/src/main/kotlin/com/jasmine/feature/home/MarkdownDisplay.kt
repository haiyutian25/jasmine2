package com.jasmine.feature.home

import com.hrm.markdown.parser.MarkdownParserConfig
import com.hrm.markdown.parser.ast.Document

/**
 * markdown-renderer 1.8.1 的行内流式布局缓存只按内容 revision 作为键，没有包含块自身的 stableId。
 * 两个内容完全相同的块（例如两段都只有同一个行内代码）会命中同一份布局，
 * 第二块因此拿不到自己的行内组件占位符而抛出 Missing inline widget for placeholder。
 *
 * 给每个非空文本行追加一个不可见的唯一标记，让不同块的内容 revision 不再相同；
 * 代码块和结构性语法行保持原样，避免改变可见内容或 Markdown 结构。
 */
internal fun markdownForDisplay(source: String): String {
    if (source.isEmpty()) return source
    val lines = source.split('\n')
    val tableLines = tableLineIndexes(lines)
    val result = StringBuilder(source.length + lines.size * 12)
    var fenceChar: Char? = null
    var fenceLength = 0
    var inMathBlock = false

    lines.forEachIndexed { index, line ->
        if (index > 0) result.append('\n')
        val core = stripBlockquotePrefix(line)
        val fence = FenceRegex.find(core)

        if (fenceChar != null) {
            result.append(line)
            if (fence != null) {
                val run = fence.value
                if (run[0] == fenceChar && run.length >= fenceLength) {
                    fenceChar = null
                    fenceLength = 0
                }
            }
            return@forEachIndexed
        }
        if (fence != null) {
            fenceChar = fence.value[0]
            fenceLength = fence.value.length
            result.append(line)
            return@forEachIndexed
        }
        if (inMathBlock) {
            result.append(line)
            if (core.trim() == "$$") inMathBlock = false
            return@forEachIndexed
        }
        if (core.trim() == "$$") {
            inMathBlock = true
            result.append(line)
            return@forEachIndexed
        }

        val trimmedEnd = line.trimEnd()
        if (
            trimmedEnd.isEmpty() || core.isBlank() || index in tableLines ||
            isIndentedCode(line) || isStructuralLine(core)
        ) {
            result.append(line)
            return@forEachIndexed
        }

        val trailing = line.substring(trimmedEnd.length)
        val hardBreakBackslash = trimmedEnd.endsWith("\\") && !trimmedEnd.endsWith("\\\\")
        val contentEnd = if (hardBreakBackslash) trimmedEnd.length - 1 else trimmedEnd.length
        result.append(line, 0, contentEnd)
        result.append(invisibleLineMarker(index))
        if (hardBreakBackslash) result.append('\\')
        result.append(trailing)
        return@forEachIndexed
    }
    return result.toString()
}

private val FenceRegex = Regex("""^ {0,3}(`{3,}|~{3,})""")
private val TableDelimiterRegex = Regex("""^\s*\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)+\|?\s*$""")
private val ThematicBreakRegex = Regex("""^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$""")
private val SetextUnderlineRegex = Regex("""^ {0,3}(?:=+|-+)[ \t]*$""")
private val LinkReferenceRegex = Regex("""^ {0,3}\[[^\]]+\]:""")
private val HtmlLineRegex = Regex("""^ {0,3}<""")

private fun stripBlockquotePrefix(line: String): String {
    var index = 0
    while (index < line.length) {
        var cursor = index
        var spaces = 0
        while (cursor < line.length && line[cursor] == ' ' && spaces < 3) {
            cursor++
            spaces++
        }
        if (cursor < line.length && line[cursor] == '>') {
            cursor++
            if (cursor < line.length && line[cursor] == ' ') cursor++
            index = cursor
        } else {
            break
        }
    }
    return line.substring(index)
}

private fun isIndentedCode(line: String): Boolean {
    if (line.startsWith('\t')) return true
    var spaces = 0
    while (spaces < line.length && line[spaces] == ' ') spaces++
    return spaces >= 4
}

private fun isStructuralLine(core: String): Boolean =
    ThematicBreakRegex.matches(core) ||
        SetextUnderlineRegex.matches(core) ||
        LinkReferenceRegex.containsMatchIn(core) ||
        HtmlLineRegex.containsMatchIn(core)

/** 标记一段简单的表格块，表格单元格由独立布局处理，不需要追加标记。 */
private fun tableLineIndexes(lines: List<String>): Set<Int> {
    val marked = mutableSetOf<Int>()
    var index = 0
    while (index < lines.size - 1) {
        val header = stripBlockquotePrefix(lines[index])
        val delimiter = stripBlockquotePrefix(lines[index + 1])
        if ('|' in header && TableDelimiterRegex.matches(delimiter)) {
            marked += index
            marked += index + 1
            var row = index + 2
            while (row < lines.size) {
                val candidate = stripBlockquotePrefix(lines[row])
                if (candidate.isBlank() || '|' !in candidate) break
                marked += row
                row++
            }
            index = row
        } else {
            index++
        }
    }
    return marked
}

/** 用零宽字符编码行号，内容相同但位置不同的块会得到不同的内容 revision。 */
private fun invisibleLineMarker(index: Int): String {
    var value = index + 1
    val marker = StringBuilder()
    while (value > 0) {
        marker.append(if ((value and 1) == 1) '\u200B' else '\u200C')
        value = value shr 1
    }
    return marker.toString()
}

/**
 * 缓存已解析的 Markdown 文档，避免 LazyColumn 回收消息项后重新滚回时再次解析和显示加载占位。
 * 文档只在非流式消息稳定后写入，按最近使用淘汰，并限制总字符量。
 */
internal object MarkdownDocumentCache {
    private const val MaxEntries = 96
    private const val MaxSourceChars = 1_500_000
    private val parserConfig = MarkdownParserConfig.LlmStreaming
    private val cache = LinkedHashMap<String, Document>(16, 0.75f, true)
    private var sourceChars = 0

    @Synchronized
    fun get(source: String): Document? = cache[source]

    fun prefetch(source: String): Document {
        get(source)?.let { return it }
        val document = parserConfig.newParser().parse(markdownForDisplay(source))
        put(source, document)
        return document
    }

    @Synchronized
    private fun put(source: String, document: Document) {
        if (cache.containsKey(source)) {
            cache[source] = document
            return
        }
        cache[source] = document
        sourceChars += source.length
        val iterator = cache.entries.iterator()
        while (cache.size > MaxEntries || sourceChars > MaxSourceChars) {
            if (!iterator.hasNext()) break
            val eldest = iterator.next()
            sourceChars -= eldest.key.length
            iterator.remove()
        }
    }
}
