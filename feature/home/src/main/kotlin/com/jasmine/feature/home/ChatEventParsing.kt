package com.jasmine.feature.home

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

internal enum class ChatToolKind {
    SKILL, MCP, WEB, WRITE, EDIT, SHELL, PYTHON, TEST, READ, LIST, SEARCH_FILES, TOOL
}

internal data class WebSource(
    val title: String,
    val url: String,
    val domain: String,
    val snippet: String? = null,
)

internal enum class ChatDiffKind { CONTEXT, ADDED, REMOVED }

internal data class ChatDiffLine(val text: String, val kind: ChatDiffKind)

internal data class DataTableModel(
    val columns: List<String>,
    val rows: List<List<String>>,
)

internal data class McpData(
    val callName: String,
    val table: DataTableModel?,
    val inputPretty: String,
    val outputPretty: String?,
    val rawOutput: String?,
)

internal data class ChatToolPresentation(
    val kind: ChatToolKind,
    val label: String,
    val runningLabel: String,
    val hint: String? = null,
    val purpose: String? = null,
    val badge: String? = null,
    val defaultExpanded: Boolean = false,
    val sources: List<WebSource> = emptyList(),
    val added: Int = 0,
    val removed: Int = 0,
)

private val PrettyJson = Json { prettyPrint = true }

internal fun parseJsonObject(raw: String?): JsonObject? {
    val text = raw?.trim().orEmpty()
    if (text.isEmpty() || !text.startsWith("{")) return null
    if (text.length > 32_768) return null
    return runCatching { Json.parseToJsonElement(text) as? JsonObject }.getOrNull()
}

internal fun prettyJsonOrNull(raw: String?): String? {
    val text = raw?.trim().orEmpty()
    if (text.isEmpty() || (text[0] != '{' && text[0] != '[')) return null
    if (text.length > 200_000) return null
    return runCatching {
        PrettyJson.encodeToString(JsonElement.serializer(), Json.parseToJsonElement(text))
    }.getOrNull()
}

internal fun JsonObject?.stringField(vararg keys: String): String? = keys.firstNotNullOfOrNull { key ->
    (this?.get(key) as? JsonPrimitive)?.takeIf { it.isString }?.content?.trim()?.takeIf { it.isNotEmpty() }
}

internal fun JsonObject?.rawStringField(vararg keys: String): String? = keys.firstNotNullOfOrNull { key ->
    (this?.get(key) as? JsonPrimitive)?.takeIf { it.isString }?.content
}

private fun normalized(name: String): String = name.trim().lowercase().replace('-', '_')

internal fun toolKindFor(name: String): ChatToolKind {
    val key = normalized(name)
    return when {
        key.startsWith("mcp__") || key == "mcp" || key.startsWith("mcp_") -> ChatToolKind.MCP
        key in setOf(
            "skill", "skills", "load_skill", "use_skill", "read_skill", "run_skill", "invoke_skill",
        ) || key.startsWith("skill_") -> ChatToolKind.SKILL
        key in setOf("web_search", "websearch", "search_web", "web_search_tool", "browse", "fetch_url") ->
            ChatToolKind.WEB
        key in setOf("write_file", "write", "save_file", "create_file", "file_write", "create") ->
            ChatToolKind.WRITE
        key in setOf("edit", "edit_file", "apply_patch", "multiedit", "file_diff", "str_replace", "replace_file", "patch") ->
            ChatToolKind.EDIT
        key in setOf("bash", "shell", "linux_shell", "exec_command", "run_command", "terminal", "run_terminal_cmd", "execute_command") ->
            ChatToolKind.SHELL
        key in setOf("python", "run_python", "python_execute", "execute_python", "run_python_script", "py") ->
            ChatToolKind.PYTHON
        key in setOf("test", "run_tests", "pytest", "run_test") -> ChatToolKind.TEST
        key in setOf("list_directory", "list_files", "list_dir", "ls", "list_project", "get_directory_tree") ->
            ChatToolKind.LIST
        key in setOf("search_files", "grep", "glob", "find_files", "search_in_files") -> ChatToolKind.SEARCH_FILES
        key in setOf("read_file", "read", "open_file", "cat", "view_file") -> ChatToolKind.READ
        else -> ChatToolKind.TOOL
    }
}

private fun filenameOf(path: String): String = path.substringAfterLast('/').substringAfterLast('\\')

internal fun chatToolPresentation(card: ChatToolCardUi): ChatToolPresentation {
    val kind = toolKindFor(card.name)
    val args = parseJsonObject(card.arguments)
    val rawArgs = card.arguments.trim().takeIf { it.isNotEmpty() && !it.startsWith("{") }

    return when (kind) {
        ChatToolKind.MCP -> {
            val info = parseMcpName(card.name)
            val server = args.stringField("server", "server_name", "mcp_server") ?: info.server
            val display = server?.let(::displayName) ?: "MCP"
            ChatToolPresentation(
                kind = kind,
                label = display,
                runningLabel = "正在查询 $display",
                hint = args.stringField("description", "action", "purpose"),
                badge = "MCP",
            )
        }
        ChatToolKind.WEB -> {
            val sources = parseWebSources(card.output, card.arguments)
            val label = if (sources.isNotEmpty()) "搜索了 ${sources.size} 个来源" else "搜索了参考资料"
            ChatToolPresentation(
                kind = kind,
                label = label,
                runningLabel = "正在搜索参考资料",
                defaultExpanded = true,
                sources = sources,
            )
        }
        ChatToolKind.SKILL -> {
            val skill = args.stringField("skill", "skill_name", "skillName", "name")
            val action = args.stringField("action", "title", "label")
            val label = action ?: friendlySkillLabel(skill) ?: skill?.let { "使用 $it" } ?: "使用 Skill"
            ChatToolPresentation(
                kind = kind,
                label = label,
                runningLabel = "正在$label",
                badge = "Skill",
            )
        }
        ChatToolKind.WRITE -> {
            val path = args.stringField("path", "file_path", "file", "filename", "name") ?: "文件"
            ChatToolPresentation(
                kind = kind,
                label = "写入文件",
                runningLabel = "正在写入文件",
                hint = filenameOf(path),
                defaultExpanded = true,
            )
        }
        ChatToolKind.EDIT -> {
            val path = args.stringField("path", "file_path", "file", "filename") ?: extractDiffPath(card.output)
            val filename = path?.let(::filenameOf)?.takeIf { it.isNotBlank() }
            val diff = buildChatDiffLines(card)
            val added = diff.count { it.kind == ChatDiffKind.ADDED }
            val removed = diff.count { it.kind == ChatDiffKind.REMOVED }
            ChatToolPresentation(
                kind = kind,
                label = if (filename != null) "修改 $filename" else "修改文件",
                runningLabel = if (filename != null) "正在修改 $filename" else "正在修改文件",
                hint = if (added > 0 || removed > 0) "+$added −$removed" else null,
                defaultExpanded = true,
                added = added,
                removed = removed,
            )
        }
        ChatToolKind.SHELL -> {
            val command = args.stringField("command", "cmd", "script") ?: rawArgs
            ChatToolPresentation(
                kind = kind,
                label = "运行命令",
                runningLabel = "正在运行命令",
                hint = command?.lineSequence()?.firstOrNull()?.trim()?.takeIf { it.isNotEmpty() }?.let(::shortHint),
                purpose = args.stringField("purpose"),
            )
        }
        ChatToolKind.PYTHON -> ChatToolPresentation(
            kind = kind,
            label = "运行 Python 脚本",
            runningLabel = "正在运行 Python 脚本",
            defaultExpanded = true,
        )
        ChatToolKind.TEST -> ChatToolPresentation(
            kind = kind,
            label = "运行测试",
            runningLabel = "正在运行测试",
        )
        ChatToolKind.READ -> {
            val path = args.stringField("path", "file_path", "file", "filename") ?: rawArgs
            ChatToolPresentation(
                kind = kind,
                label = "读取文件",
                runningLabel = "正在读取文件",
                hint = path?.let(::filenameOf)?.takeIf { it.isNotBlank() } ?: path,
            )
        }
        ChatToolKind.LIST -> {
            val path = args.stringField("path", "directory", "dir") ?: rawArgs
            ChatToolPresentation(
                kind = kind,
                label = "查看目录",
                runningLabel = "正在查看目录",
                hint = path?.let(::filenameOf)?.takeIf { it.isNotBlank() },
                defaultExpanded = true,
            )
        }
        ChatToolKind.SEARCH_FILES -> {
            val query = args.stringField("query", "pattern", "q", "keyword") ?: rawArgs
            ChatToolPresentation(
                kind = kind,
                label = "搜索文件",
                runningLabel = "正在搜索文件",
                hint = query?.let(::shortHint),
                defaultExpanded = true,
            )
        }
        ChatToolKind.TOOL -> {
            val key = normalized(card.name)
            val known = when (key) {
                "get_ui_reference" -> "查询 UI 语法" to "正在查询 UI 语法"
                else -> null
            }
            val fallback = card.name.ifBlank { "调用工具" }
            ChatToolPresentation(
                kind = kind,
                label = known?.first ?: fallback,
                runningLabel = known?.second ?: "正在调用 $fallback",
                hint = args.stringField("path", "file_path", "query", "command", "description"),
            )
        }
    }
}

private fun shortHint(text: String): String =
    if (text.length > 42) text.take(42).trimEnd() + "…" else text

private fun friendlySkillLabel(skill: String?): String? = when (skill?.lowercase()) {
    null, "" -> null
    "growth-report", "report" -> "生成分析简报"
    "summarize", "brief" -> "提炼关键信息"
    "export-csv", "csv" -> "生成 CSV"
    else -> null
}

private fun displayName(raw: String): String = raw.trim().split('_', '-')
    .filter { it.isNotEmpty() }
    .joinToString(" ") { part -> part.replaceFirstChar { char -> char.uppercase() } }

internal data class McpNameInfo(val server: String?, val tool: String)

internal fun parseMcpName(name: String): McpNameInfo {
    val trimmed = name.trim()
    if (trimmed.contains("__")) {
        val parts = trimmed.split("__")
        if (parts.size >= 3 && parts[0].equals("mcp", ignoreCase = true)) {
            return McpNameInfo(parts[1], parts.drop(2).joinToString("__"))
        }
        if (parts.size >= 2) return McpNameInfo(parts[0], parts.drop(1).joinToString("__"))
    }
    val dot = trimmed.indexOf('.')
    if (dot > 0 && dot < trimmed.lastIndex) {
        return McpNameInfo(trimmed.substring(0, dot), trimmed.substring(dot + 1))
    }
    return McpNameInfo(null, trimmed.ifBlank { "mcp" })
}

internal fun parseMcpData(card: ChatToolCardUi): McpData {
    val args = parseJsonObject(card.arguments)
    val info = parseMcpName(card.name)
    val server = args.stringField("server", "server_name", "mcp_server") ?: info.server
    val tool = args.stringField("tool", "tool_name", "action") ?: info.tool
    val callName = if (server != null) "$server.$tool" else tool
    val table = parseDataTable(card.output)
    val rawOutput = card.output?.takeIf { it.isNotBlank() }
    return McpData(
        callName = callName,
        table = table,
        inputPretty = prettyJsonOrNull(card.arguments) ?: card.arguments.ifBlank { "{}" },
        outputPretty = prettyJsonOrNull(card.output) ?: rawOutput,
        rawOutput = rawOutput,
    )
}

private fun parseDataTable(raw: String?): DataTableModel? {
    if (raw.isNullOrBlank()) return null
    val root = runCatching { Json.parseToJsonElement(raw.trim()) }.getOrNull() ?: return null
    val objects = findRowObjects(root) ?: return null
    if (objects.isEmpty()) return null
    val columns = LinkedHashSet<String>()
    objects.forEach { obj -> obj.keys.forEach(columns::add) }
    val cols = columns.toList()
    val rows = objects.map { obj -> cols.map { key -> cellText(obj[key]) } }
    return DataTableModel(cols, rows)
}

private fun findRowObjects(element: JsonElement, depth: Int = 0): List<JsonObject>? {
    if (depth > 8) return null
    when (element) {
        is JsonArray -> {
            val objects = element.filterIsInstance<JsonObject>()
            if (objects.isNotEmpty()) return objects
            element.forEach { child -> findRowObjects(child, depth + 1)?.let { return it } }
        }
        is JsonObject -> {
            for (key in listOf("rows", "results", "data", "items", "records", "result")) {
                val value = element[key] ?: continue
                if (value is JsonArray) {
                    val objects = value.filterIsInstance<JsonObject>()
                    if (objects.isNotEmpty()) return objects
                }
            }
            for (value in element.values) {
                if (value is JsonPrimitive && value.isString) {
                    val text = value.content.trim()
                    if ((text.startsWith("{") || text.startsWith("[")) && text.length < 200_000) {
                        runCatching { Json.parseToJsonElement(text) }.getOrNull()?.let { nested ->
                            findRowObjects(nested, depth + 1)?.let { return it }
                        }
                    }
                } else {
                    findRowObjects(value, depth + 1)?.let { return it }
                }
            }
        }
        else -> Unit
    }
    return null
}

private fun cellText(element: JsonElement?): String = when (element) {
    null, JsonNull -> ""
    is JsonPrimitive -> element.content
    else -> element.toString()
}

internal fun parseWebSources(output: String?, arguments: String?): List<WebSource> {
    val fromJson = parseSourcesFromJson(output)
    if (fromJson.isNotEmpty()) return fromJson
    val text = output.orEmpty()
    val markdown = Regex("""\[([^\]]+)]\((https?://[^)\s]+)\)""").findAll(text).map { match ->
        val url = match.groupValues[2]
        WebSource(match.groupValues[1].trim().ifBlank { domainOf(url) }, url, domainOf(url))
    }.toList()
    if (markdown.isNotEmpty()) return markdown.distinctBy { it.url }
    val jsonUrl = Regex("\"url\"\\s*:\\s*\"(https?://[^\"]+)\"\\s*,\\s*\"title\"\\s*:\\s*\"([^\"]+)\"").findAll(text)
        .map { WebSource(it.groupValues[2], it.groupValues[1], domainOf(it.groupValues[1])) }.toList()
    if (jsonUrl.isNotEmpty()) return jsonUrl.distinctBy { it.url }
    val bare = Regex("""https?://[^\s"'<>)\]]+""").findAll(text).map { match ->
        val url = match.value.trimEnd('.', ',', ';', '，', '。', '；')
        WebSource(domainOf(url), url, domainOf(url))
    }.toList()
    return bare.distinctBy { it.url }
}

private fun parseSourcesFromJson(raw: String?): List<WebSource> {
    if (raw.isNullOrBlank()) return emptyList()
    val root = runCatching { Json.parseToJsonElement(raw.trim()) }.getOrNull() ?: return emptyList()
    val out = mutableListOf<WebSource>()
    fun visit(element: JsonElement, depth: Int) {
        if (depth > 8) return
        when (element) {
            is JsonArray -> element.forEach { visit(it, depth + 1) }
            is JsonObject -> {
                val url = element.stringField("url", "link", "href", "uri")
                if (!url.isNullOrBlank() && (url.startsWith("http://") || url.startsWith("https://"))) {
                    val domain = domainOf(url)
                    val title = element.stringField("title", "name", "headline") ?: domain
                    val snippet = element.stringField("snippet", "description", "summary", "content")
                    out += WebSource(title, url, domain, snippet)
                } else {
                    for (value in element.values) {
                        if (value is JsonPrimitive && value.isString) {
                            val text = value.content.trim()
                            if ((text.startsWith("{") || text.startsWith("[")) && text.length < 100_000) {
                                runCatching { Json.parseToJsonElement(text) }.getOrNull()?.let { visit(it, depth + 1) }
                            }
                        } else {
                            visit(value, depth + 1)
                        }
                    }
                }
            }
            else -> Unit
        }
    }
    visit(root, 0)
    return out.distinctBy { it.url }
}

internal fun domainOf(url: String): String {
    val match = Regex("""^[a-zA-Z][\w+.-]*://([^/]+)""").find(url.trim())
    val host = match?.groupValues?.get(1) ?: url.trim()
    return host.removePrefix("www.").substringBefore(':').ifBlank { url.trim() }
}

internal fun buildChatDiffLines(card: ChatToolCardUi): List<ChatDiffLine> {
    val args = parseJsonObject(card.arguments)
    val patch = args.rawStringField("patch", "diff")
    val fromPatch = parseUnifiedDiff(patch)
    if (fromPatch.isNotEmpty()) return fromPatch
    val old = args.rawStringField("old_string", "oldStr", "old", "search", "before")
    val new = args.rawStringField("new_string", "newStr", "new", "replace", "after")
    if (old != null || new != null) {
        return buildList {
            old?.lines()?.filter { it.isNotEmpty() }?.forEach { add(ChatDiffLine("- $it", ChatDiffKind.REMOVED)) }
            new?.lines()?.filter { it.isNotEmpty() }?.forEach { add(ChatDiffLine("+ $it", ChatDiffKind.ADDED)) }
        }
    }
    return parseUnifiedDiff(card.output, strict = true)
}

private fun parseUnifiedDiff(text: String?, strict: Boolean = false): List<ChatDiffLine> {
    val lines = text?.lines() ?: return emptyList()
    if (strict) {
        val looksLikeDiff = lines.any {
            it.startsWith("diff --git") || it.startsWith("@@") || it.startsWith("--- ") || it.startsWith("+++ ")
        }
        if (!looksLikeDiff) return emptyList()
    }
    val result = mutableListOf<ChatDiffLine>()
    for (line in lines) {
        val kind = when {
            line.startsWith("diff --git") || line.startsWith("index ") ||
                line.startsWith("--- ") || line.startsWith("+++ ") || line.startsWith("@@") -> continue
            line.startsWith("+") -> ChatDiffKind.ADDED
            line.startsWith("-") -> ChatDiffKind.REMOVED
            line.startsWith(" ") -> ChatDiffKind.CONTEXT
            else -> continue
        }
        result += ChatDiffLine(line, kind)
    }
    return result
}

private fun extractDiffPath(output: String?): String? {
    val lines = output?.lines() ?: return null
    val header = lines.firstOrNull { it.startsWith("+++ ") || it.startsWith("--- ") } ?: return null
    val path = header.removePrefix("+++ ").removePrefix("--- ").trim().substringBefore('\t')
    if (path == "/dev/null") return null
    return path.removePrefix("a/").removePrefix("b/")
}
