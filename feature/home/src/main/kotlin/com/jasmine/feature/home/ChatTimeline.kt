package com.jasmine.feature.home

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.KeyboardArrowRight
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.composables.icons.lucide.R as LucideR
import com.jasmine.domain.model.ChatCompaction
import com.jasmine.domain.model.ChatCompactionPhase
import com.jasmine.domain.model.ChatCompactionReason
import kotlin.math.roundToInt
import java.util.Locale

internal data class ChatEventPalette(
    val ink: Color,
    val text: Color,
    val secondary: Color,
    val muted: Color,
    val line: Color,
    val primary: Color,
    val tint: Color,
    val green: Color,
    val red: Color,
    val selectionBg: Color,
    val selectionLine: Color,
    val purple: Color,
    val tagBg: Color,
    val tagInk: Color,
    val skillTagBg: Color,
    val skillTagInk: Color,
    val thoughtColor: Color,
    val insideColor: Color,
    val dark: Boolean,
)

@Composable
internal fun chatEventPalette(): ChatEventPalette {
    val scheme = MaterialTheme.colorScheme
    val dark = scheme.background.luminance() < 0.5f
    return remember(dark, scheme.primary, scheme.onSurface, scheme.surface, scheme.background) {
        if (!dark) {
            ChatEventPalette(
                ink = Color(0xFF1D202A),
                text = Color(0xFF454A57),
                secondary = Color(0xFF777D8B),
                muted = Color(0xFF969BA6),
                line = Color(0xFFE9EBF1),
                primary = Color(0xFF5863F5),
                tint = Color(0xFFEEF0FF),
                green = Color(0xFF079E78),
                red = Color(0xFFE55B5C),
                selectionBg = Color(0xFFF3F5F9),
                selectionLine = Color(0xFFE2E5ED),
                purple = Color(0xFF8654DA),
                tagBg = Color(0xFFE6F8F0),
                tagInk = Color(0xFF098767),
                skillTagBg = Color(0xFFF1ECFF),
                skillTagInk = Color(0xFF8654DA),
                thoughtColor = Color(0xFF777C89),
                insideColor = Color(0xFF606676),
                dark = false,
            )
        } else {
            ChatEventPalette(
                ink = scheme.onSurface,
                text = scheme.onSurface,
                secondary = Color(0xFFB5BBC9),
                muted = Color(0xFF8E95A5),
                line = Color(0xFF343A4B),
                primary = if (scheme.primary == Color.Unspecified) Color(0xFF8E96FF) else scheme.primary,
                tint = Color(0x268E96FF),
                green = Color(0xFF58D5A8),
                red = Color(0xFFFF8E8E),
                selectionBg = Color(0xFF1C2030),
                selectionLine = Color(0xFF343A4C),
                purple = Color(0xFFC3A6FF),
                tagBg = Color(0xFF163A31),
                tagInk = Color(0xFF7BE0BD),
                skillTagBg = Color(0xFF2D2440),
                skillTagInk = Color(0xFFC3A6FF),
                thoughtColor = Color(0xFF9AA0B4),
                insideColor = Color(0xFFAEB4C4),
                dark = true,
            )
        }
    }
}

private sealed interface TimelineEntry {
    data class Thought(
        val text: String,
        val running: Boolean,
        val seconds: Int?,
    ) : TimelineEntry

    data class Tool(val index: Int, val card: ChatToolCardUi) : TimelineEntry
    data class Compact(val card: ChatCompactionUi) : TimelineEntry
}

private fun buildTimelineEntries(message: ChatMessageUi): List<TimelineEntry> {
    val entries = mutableListOf<TimelineEntry>()
    val pending = message.compactions.filterNot { it.afterAnswer }
    val byToolCount = pending.groupBy { it.toolsBefore }
    val added = mutableSetOf<Long>()

    fun addCompactions(count: Int) {
        byToolCount[count]?.forEach { card ->
            if (added.add(card.snapshot.id)) entries += TimelineEntry.Compact(card)
        }
    }

    addCompactions(0)
    if (message.reasoning.isNotBlank()) {
        entries += TimelineEntry.Thought(
            text = message.reasoning,
            running = message.isThinking,
            seconds = message.reasoningSeconds,
        )
    }
    message.toolCards.forEachIndexed { index, card ->
        entries += TimelineEntry.Tool(index, card)
        addCompactions(index + 1)
    }
    pending.forEach { card ->
        if (added.add(card.snapshot.id)) entries += TimelineEntry.Compact(card)
    }
    return entries
}

@Composable
internal fun ChatUserBubble(content: String, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val dark = scheme.background.luminance() < 0.5f
    val bubbleBg = if (dark) scheme.surfaceVariant else Color(0xFFEFF1FF)
    val bubbleInk = if (dark) scheme.onSurface else Color(0xFF212334)
    BoxWithConstraints(modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) {
        Box(
            modifier = Modifier
                .widthIn(max = maxWidth * 0.86f)
                .background(
                    bubbleBg,
                    RoundedCornerShape(
                        topStart = 19.dp,
                        topEnd = 19.dp,
                        bottomEnd = 5.dp,
                        bottomStart = 19.dp,
                    ),
                )
                .padding(horizontal = 16.dp, vertical = 11.dp),
        ) {
            Text(
                text = content,
                color = bubbleInk,
                fontSize = 15.5.sp,
                lineHeight = 24.8.sp,
                letterSpacing = 0.02.sp,
            )
        }
    }
}

@Composable
internal fun ChatAssistantTimeline(
    message: ChatMessageUi,
    onCopyResult: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
) {
    val entries = remember(
        message.reasoning,
        message.reasoningSeconds,
        message.isStreaming,
        message.toolCards,
        message.compactions,
    ) {
        buildTimelineEntries(message)
    }
    if (entries.isEmpty()) return
    val palette = chatEventPalette()
    Column(modifier) {
        entries.forEachIndexed { index, entry ->
            TimelineEventSlot(isLast = index == entries.lastIndex, lineColor = palette.line) {
                when (entry) {
                    is TimelineEntry.Thought -> ChatThoughtEventRow(entry, palette)
                    is TimelineEntry.Tool -> key(entry.index, entry.card.callId) {
                        ChatToolEventRow(entry.card, onCopyResult, palette)
                    }
                    is TimelineEntry.Compact -> key(entry.card.snapshot.id) {
                        ChatCompactionEventRow(entry.card, palette)
                    }
                }
            }
        }
    }
}

@Composable
private fun TimelineEventSlot(
    isLast: Boolean,
    lineColor: Color,
    content: @Composable () -> Unit,
) {
    Column(
        modifier = Modifier.fillMaxWidth().drawBehind {
            if (!isLast) {
                val x = 11.5.dp.toPx()
                val top = 31.5.dp.toPx()
                val bottom = size.height + 5.5.dp.toPx()
                if (bottom > top) {
                    drawRect(
                        color = lineColor,
                        topLeft = Offset(x, top),
                        size = Size(1.dp.toPx(), bottom - top),
                    )
                }
            }
        },
    ) {
        content()
    }
}

@Composable
private fun ChatThoughtEventRow(
    entry: TimelineEntry.Thought,
    palette: ChatEventPalette,
) {
    var manual by remember { mutableStateOf<Boolean?>(null) }
    val expanded = manual ?: false
    val toggle = {
        if (!entry.running) manual = !expanded
    }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 37.dp)
            .clip(RoundedCornerShape(9.dp))
            .clickable(enabled = !entry.running, onClick = toggle)
            .padding(end = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        EventIconBox {
            AssetIcon(
                name = "atom",
                tint = palette.thoughtColor,
                modifier = Modifier.size(20.dp),
                contentDescription = "思考",
            )
        }
        if (entry.running) {
            LiveShimmerText("思考中…", palette, Modifier.weight(1f), 14.sp)
            EventSpinner(palette)
        } else {
            Row(
                modifier = Modifier.weight(1f),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                val label = entry.seconds?.let { "已思考 $it 秒" } ?: "思考过程"
                Text(
                    text = label,
                    color = palette.thoughtColor,
                    fontSize = 14.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                EventChevron(expanded, palette)
                Spacer(Modifier.weight(1f))
            }
        }
    }
    if (expanded && entry.text.isNotBlank()) {
        Text(
            text = entry.text,
            modifier = Modifier.fillMaxWidth().padding(start = 34.dp, end = 1.dp, top = 4.dp, bottom = 9.dp),
            color = palette.insideColor,
            fontSize = 13.sp,
            lineHeight = 23.sp,
        )
    }
}

@Composable
internal fun ChatCompactionEventRow(
    card: ChatCompactionUi,
    palette: ChatEventPalette = chatEventPalette(),
) {
    val event = card.snapshot
    val running = card.isRunning
    val canExpand = event.beforeMessages > 0 || event.summaryChars > 0 ||
        event.afterTokens != null || event.retries > 0
    var manual by remember { mutableStateOf<Boolean?>(null) }
    val expanded = canExpand && (manual ?: false)
    val toggle = {
        if (!running && canExpand) manual = !expanded
    }
    val status = compactionStatus(event.phase)

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 37.dp)
            .clip(RoundedCornerShape(9.dp))
            .clickable(enabled = !running && canExpand, onClick = toggle)
            .padding(end = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        EventIconBox {
            Icon(
                painter = painterResource(LucideR.drawable.lucide_ic_archive),
                contentDescription = null,
                tint = palette.primary,
                modifier = Modifier.size(18.dp),
            )
        }
        if (running) {
            LiveShimmerText("${compactionLabel(event.phase)}…", palette, Modifier.weight(1f), 14.sp)
            EventSpinner(palette)
        } else {
            Row(
                modifier = Modifier.weight(1f),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = compactionLabel(event.phase),
                    color = if (status == ToolStatus.FAILED) palette.red else palette.text,
                    fontSize = 14.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                compactionHint(event)?.let { hint ->
                    Text(
                        text = hint,
                        color = palette.secondary,
                        fontSize = 13.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                }
                if (canExpand) EventChevron(expanded, palette)
                Spacer(Modifier.weight(1f))
                EventMeta(card.durationMs, status, palette)
            }
        }
    }
    if (running) CompactTrack(palette)
    if (expanded) {
        Box(Modifier.fillMaxWidth().padding(start = 34.dp, end = 1.dp, top = 4.dp, bottom = 9.dp)) {
            CompactionSummaryDetail(event, palette)
        }
    }
}

private fun compactionLabel(phase: ChatCompactionPhase): String = when (phase) {
    ChatCompactionPhase.STARTED, ChatCompactionPhase.PROGRESS -> "正在压缩上下文"
    ChatCompactionPhase.RETRYING -> "正在重试压缩"
    ChatCompactionPhase.COMPLETED -> "已压缩上下文"
    ChatCompactionPhase.FAILED -> "上下文压缩失败"
    ChatCompactionPhase.CANCELLED -> "已停止压缩上下文"
}

private fun compactionStatus(phase: ChatCompactionPhase): ToolStatus = when (phase) {
    ChatCompactionPhase.STARTED, ChatCompactionPhase.PROGRESS, ChatCompactionPhase.RETRYING -> ToolStatus.RUNNING
    ChatCompactionPhase.COMPLETED -> ToolStatus.SUCCEEDED
    ChatCompactionPhase.FAILED -> ToolStatus.FAILED
    ChatCompactionPhase.CANCELLED -> ToolStatus.CANCELLED
}

private fun compactionHint(event: ChatCompaction): String? = when (event.phase) {
    ChatCompactionPhase.COMPLETED -> if (event.beforeMessages > 0) "${event.beforeMessages} 条消息" else null
    else -> null
}

@Composable
private fun CompactTrack(palette: ChatEventPalette) {
    val density = LocalDensity.current
    BoxWithConstraints(
        modifier = Modifier
            .fillMaxWidth()
            .padding(start = 34.dp, end = 3.dp, bottom = 9.dp)
            .height(3.dp)
            .clip(RoundedCornerShape(3.dp))
            .background(palette.tint),
    ) {
        val trackWidthPx = with(density) { maxWidth.toPx() }
        val barWidth = maxWidth * 0.42f
        val barWidthPx = with(density) { barWidth.toPx() }
        val transition = rememberInfiniteTransition(label = "compact-track")
        val slide by transition.animateFloat(
            initialValue = 0f,
            targetValue = 1f,
            animationSpec = infiniteRepeatable(
                animation = tween(1300, easing = FastOutSlowInEasing),
                repeatMode = RepeatMode.Reverse,
            ),
            label = "compact-slide",
        )
        Box(
            modifier = Modifier
                .width(barWidth)
                .height(3.dp)
                .graphicsLayer { translationX = slide * (trackWidthPx - barWidthPx) }
                .background(
                    Brush.horizontalGradient(
                        listOf(Color(0xFFA4B3FF), palette.primary, Color(0xFFA4B3FF)),
                    ),
                    RoundedCornerShape(3.dp),
                ),
        )
    }
}

@Composable
private fun CompactionSummaryDetail(event: ChatCompaction, palette: ChatEventPalette) {
    val lines = buildList {
        add("触发原因：${compactionReasonText(event.reason)}")
        val after = event.afterTokens
        if (after != null) {
            add(
                "上下文用量：${formatCompactTokens(event.beforeTokens)} → " +
                    "${formatCompactTokens(after)} tokens",
            )
        } else {
            add("压缩前上下文：${formatCompactTokens(event.beforeTokens)} tokens")
        }
        if (event.beforeMessages > 0) {
            val messages = event.afterMessages?.let { "${event.beforeMessages} → $it 条" } ?: "${event.beforeMessages} 条"
            add("上下文消息：$messages")
        }
        if (event.summaryChars > 0) add("摘要长度：${event.summaryChars} 字")
        if (event.retries > 0) add("重试次数：${event.retries} 次")
        if (event.phase == ChatCompactionPhase.FAILED || event.phase == ChatCompactionPhase.CANCELLED) {
            add("原有聊天记录已保留")
        }
    }
    SelectionPanel(palette) {
        Text("对话摘要", color = palette.ink, fontSize = 13.sp, fontWeight = FontWeight.Bold)
        Column(
            modifier = Modifier.padding(start = 4.dp, top = 5.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            lines.forEach { line ->
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text("•", color = palette.ink, fontSize = 13.sp, lineHeight = 22.sp)
                    Text(
                        text = line,
                        modifier = Modifier.weight(1f),
                        color = palette.ink,
                        fontSize = 13.sp,
                        lineHeight = 22.sp,
                    )
                }
            }
        }
    }
}

private fun compactionReasonText(reason: ChatCompactionReason): String = when (reason) {
    ChatCompactionReason.BUDGET -> "达到自动压缩阈值"
    ChatCompactionReason.CONTEXT_LIMIT -> "模型报告输入超限"
    ChatCompactionReason.POST_TURN -> "回合结束后自动整理"
}

@Composable
internal fun ChatToolEventRow(
    card: ChatToolCardUi,
    onCopyResult: (Boolean) -> Unit,
    palette: ChatEventPalette = chatEventPalette(),
) {
    val presentation = remember(card.name, card.arguments, card.output, card.status) {
        chatToolPresentation(card)
    }
    val detailAvailable = card.arguments.isNotBlank() || card.output != null || card.truncated
    var manual by remember { mutableStateOf<Boolean?>(null) }
    val expanded = detailAvailable && (manual ?: (presentation.defaultExpanded && !card.isRunning))
    val toggle = {
        if (!card.isRunning && detailAvailable) manual = !expanded
    }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 37.dp)
            .clip(RoundedCornerShape(9.dp))
            .clickable(enabled = !card.isRunning && detailAvailable, onClick = toggle)
            .padding(end = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        EventIconBox { ToolEventIcon(presentation.kind, palette) }
        if (card.isRunning) {
            LiveShimmerText("${presentation.runningLabel}…", palette, Modifier.weight(1f), 14.sp)
            EventSpinner(palette)
        } else {
            Row(
                modifier = Modifier.weight(1f),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = presentation.label,
                    color = palette.text,
                    fontSize = 14.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                presentation.badge?.let { TagBadge(it, palette) }
                if (presentation.kind == ChatToolKind.EDIT && (presentation.added > 0 || presentation.removed > 0)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                        if (presentation.added > 0) {
                            Text("+${presentation.added}", color = palette.green, fontSize = 13.sp)
                        }
                        if (presentation.removed > 0) {
                            Text("−${presentation.removed}", color = palette.red, fontSize = 13.sp)
                        }
                    }
                } else {
                    presentation.hint?.let { hint ->
                        Text(
                            text = hint,
                            color = palette.secondary,
                            fontSize = 13.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f, fill = false),
                        )
                    }
                }
                if (presentation.kind == ChatToolKind.WEB && presentation.sources.isNotEmpty()) {
                    WebFaviconRow(presentation.sources.take(3))
                }
                if (detailAvailable) EventChevron(expanded, palette)
                Spacer(Modifier.weight(1f))
                EventMeta(card.durationMs, card.status, palette)
            }
        }
    }
    if (expanded) {
        Box(Modifier.fillMaxWidth().padding(start = 34.dp, end = 1.dp, top = 4.dp, bottom = 9.dp)) {
            ToolEventDetail(card, presentation, palette, onCopyResult)
        }
    }
}

@Composable
internal fun ChatRespondingText(modifier: Modifier = Modifier) {
    LiveShimmerText("正在回复…", chatEventPalette(), modifier, 14.sp)
}

@Composable
private fun EventIconBox(content: @Composable () -> Unit) {
    Box(Modifier.width(24.dp), contentAlignment = Alignment.Center) {
        content()
    }
}

@Composable
private fun ToolEventIcon(kind: ChatToolKind, palette: ChatEventPalette) {
    val (asset, tint) = when (kind) {
        ChatToolKind.SKILL -> "tool" to palette.purple
        ChatToolKind.MCP -> "mcp" to palette.text
        ChatToolKind.WEB -> "globe" to palette.primary
        ChatToolKind.EDIT -> "edit" to palette.text
        ChatToolKind.SHELL, ChatToolKind.PYTHON, ChatToolKind.TEST -> "terminal" to palette.text
        ChatToolKind.WRITE, ChatToolKind.READ, ChatToolKind.LIST, ChatToolKind.SEARCH_FILES -> "file" to palette.text
        ChatToolKind.TOOL -> "tool" to palette.secondary
    }
    AssetIcon(
        name = asset,
        tint = tint,
        modifier = Modifier.size(if (kind == ChatToolKind.MCP) 20.dp else 18.dp),
        contentDescription = null,
    )
}

@Composable
private fun EventSpinner(palette: ChatEventPalette) {
    CircularProgressIndicator(
        modifier = Modifier.size(15.dp),
        color = palette.primary,
        strokeWidth = 1.8.dp,
    )
}

@Composable
private fun LiveShimmerText(
    text: String,
    palette: ChatEventPalette,
    modifier: Modifier = Modifier,
    fontSize: androidx.compose.ui.unit.TextUnit = 14.sp,
) {
    val transition = rememberInfiniteTransition(label = "live-shimmer")
    val phase by transition.animateFloat(
        initialValue = -1f,
        targetValue = 2f,
        animationSpec = infiniteRepeatable(
            animation = tween(1800, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "phase",
    )
    val colors = if (palette.dark) {
        listOf(Color(0xFF98A0FB), Color(0xFFD3D6FF), Color(0xFF98A0FB))
    } else {
        listOf(Color(0xFF50589C), Color(0xFF98A0FB), Color(0xFF50589C))
    }
    val brush = Brush.linearGradient(
        colors = colors,
        start = Offset(phase * 260f, 0f),
        end = Offset(phase * 260f + 150f, 0f),
    )
    Text(
        text = text,
        modifier = modifier,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        style = TextStyle(fontSize = fontSize, fontWeight = FontWeight.Medium, brush = brush),
    )
}

@Composable
private fun EventChevron(expanded: Boolean, palette: ChatEventPalette) {
    val angle by animateFloatAsState(if (expanded) 90f else 0f, label = "event-chevron")
    Icon(
        imageVector = Icons.Filled.KeyboardArrowRight,
        contentDescription = null,
        tint = palette.muted,
        modifier = Modifier.size(15.dp).rotate(angle),
    )
}

@Composable
private fun TagBadge(text: String, palette: ChatEventPalette) {
    val skill = text == "Skill"
    val bg = if (skill) palette.skillTagBg else palette.tagBg
    val ink = if (skill) palette.skillTagInk else palette.tagInk
    Box(
        modifier = Modifier
            .background(bg, RoundedCornerShape(5.dp))
            .padding(horizontal = 5.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            color = ink,
            fontSize = if (skill) 11.sp else 10.5.sp,
            lineHeight = 17.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
        )
    }
}

@Composable
private fun EventMeta(durationMs: Long?, status: ToolStatus, palette: ChatEventPalette) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (durationMs != null) {
            Text(
                text = formatEventDuration(durationMs),
                color = palette.muted,
                fontSize = 12.sp,
                maxLines = 1,
            )
        }
        when (status) {
            ToolStatus.SUCCEEDED -> Icon(
                imageVector = Icons.Filled.Check,
                contentDescription = "已完成",
                tint = palette.green,
                modifier = Modifier.size(14.dp),
            )
            ToolStatus.FAILED -> Text("✕", color = palette.red, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
            ToolStatus.CANCELLED, ToolStatus.INCOMPLETE -> Text("–", color = palette.muted, fontSize = 13.sp)
            ToolStatus.RUNNING -> Unit
        }
    }
}

internal fun formatEventDuration(durationMs: Long): String {
    val seconds = durationMs / 1000.0
    return if (seconds < 10) String.format(Locale.US, "%.1fs", seconds) else "${seconds.roundToInt()}s"
}

@Composable
private fun ToolEventDetail(
    card: ChatToolCardUi,
    presentation: ChatToolPresentation,
    palette: ChatEventPalette,
    onCopyResult: (Boolean) -> Unit,
) {
    when (presentation.kind) {
        ChatToolKind.WRITE -> WriteFileDetail(card, palette)
        ChatToolKind.EDIT -> {
            val lines = remember(card.name, card.arguments, card.output) { buildChatDiffLines(card) }
            if (lines.isNotEmpty()) DiffDetail(lines, palette) else GenericToolDetail(card, palette)
        }
        ChatToolKind.SHELL, ChatToolKind.PYTHON, ChatToolKind.TEST ->
            TerminalDetail(card, presentation.kind, palette, onCopyResult)
        ChatToolKind.SKILL -> SkillDetail(card, palette)
        ChatToolKind.MCP -> McpDetail(card, palette)
        ChatToolKind.WEB -> WebDetail(card, presentation, palette)
        else -> GenericToolDetail(card, palette)
    }
}

@Composable
private fun SelectionPanel(
    palette: ChatEventPalette,
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(palette.selectionBg)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        content = content,
    )
}

@Composable
private fun SelectionDivider(palette: ChatEventPalette) {
    Box(
        Modifier
            .fillMaxWidth()
            .padding(top = 7.dp)
            .height(1.dp)
            .background(palette.selectionLine),
    )
}

@Composable
private fun SelectionPre(
    text: String,
    palette: ChatEventPalette,
    color: Color = palette.ink,
    modifier: Modifier = Modifier,
) {
    Text(
        text = text,
        modifier = modifier
            .fillMaxWidth()
            .padding(top = 7.dp)
            .heightIn(max = 220.dp)
            .verticalScroll(rememberScrollState()),
        color = color,
        fontSize = 13.sp,
        lineHeight = 21.sp,
        fontFamily = FontFamily.Monospace,
    )
}

@Composable
private fun GenericToolDetail(card: ChatToolCardUi, palette: ChatEventPalette) {
    val args = parseJsonObject(card.arguments)
    val inputText = prettyJsonOrNull(card.arguments) ?: card.arguments
    val call = buildString {
        append(card.name.ifBlank { "tool" })
        if (inputText.isNotBlank() && inputText.trim() != "{}") {
            append('(')
            append(inputText.take(160).replace('\n', ' '))
            append(')')
        }
    }
    val output = card.output.orEmpty()
    SelectionPanel(palette) {
        Text(
            text = call,
            color = palette.ink,
            fontSize = 13.sp,
            fontFamily = FontFamily.Monospace,
            lineHeight = 21.sp,
        )
        if (inputText.isNotBlank() && inputText.trim() != "{}" && output.isNotBlank()) {
            SelectionDivider(palette)
            Text(
                text = inputText,
                modifier = Modifier.fillMaxWidth().padding(top = 7.dp),
                color = palette.secondary,
                fontSize = 12.sp,
                lineHeight = 20.sp,
                fontFamily = FontFamily.Monospace,
            )
        }
        if (output.isNotBlank()) {
            SelectionDivider(palette)
            SelectionPre(
                text = output,
                palette = palette,
                color = if (card.isError) palette.red else palette.ink,
                modifier = Modifier.padding(top = 0.dp),
            )
        } else if (inputText.isNotBlank() && inputText.trim() != "{}") {
            SelectionDivider(palette)
            SelectionPre(inputText, palette, modifier = Modifier.padding(top = 0.dp))
        }
        if (card.truncated) {
            Text(
                text = "内容已截断",
                color = palette.secondary,
                fontSize = 12.sp,
                modifier = Modifier.padding(top = 6.dp),
            )
        }
        if (args == null && card.arguments.isBlank() && output.isBlank()) {
            Text("无输出", color = palette.secondary, fontSize = 13.sp)
        }
    }
}

@Composable
private fun WriteFileDetail(card: ChatToolCardUi, palette: ChatEventPalette) {
    val args = parseJsonObject(card.arguments)
    val path = args.stringField("path", "file_path", "file", "filename", "name") ?: "文件"
    val content = args.rawStringField("content", "text", "contents", "data") ?: card.output.orEmpty()
    val escapedPath = path.replace("\"", "\\\"")
    val argsLabel = if (content.isNotBlank()) ", content" else ""
    val call = "${card.name.ifBlank { "write_file" }}(\"$escapedPath\"$argsLabel)"
    SelectionPanel(palette) {
        Text(
            text = call,
            color = palette.ink,
            fontSize = 13.sp,
            fontFamily = FontFamily.Monospace,
            lineHeight = 21.sp,
        )
        if (content.isNotBlank()) {
            SelectionDivider(palette)
            SelectionPre(content, palette, modifier = Modifier.padding(top = 0.dp))
        }
        if (card.truncated) {
            Text(
                text = "内容已截断",
                color = palette.secondary,
                fontSize = 12.sp,
                modifier = Modifier.padding(top = 6.dp),
            )
        }
    }
}

@Composable
private fun TerminalDetail(
    card: ChatToolCardUi,
    kind: ChatToolKind,
    palette: ChatEventPalette,
    onCopyResult: (Boolean) -> Unit,
) {
    val args = parseJsonObject(card.arguments)
    val rawScript = when (kind) {
        ChatToolKind.PYTHON -> args.rawStringField("code", "script", "command", "source")
            ?: args.stringField("code", "script", "command", "source")
            ?: card.arguments.takeIf { it.isNotBlank() && !it.trimStart().startsWith("{") }
        else -> args.stringField("command", "cmd", "script")
            ?: args.rawStringField("command", "cmd", "script")
            ?: card.arguments.takeIf { it.isNotBlank() && !it.trimStart().startsWith("{") }
    }.orEmpty()

    val displayScript = when (kind) {
        ChatToolKind.SHELL, ChatToolKind.TEST -> if (rawScript.startsWith("$")) rawScript else "$ $rawScript"
        else -> rawScript
    }
    val title = when (kind) {
        ChatToolKind.PYTHON -> args.stringField("filename", "file_path", "path")?.substringAfterLast('/') ?: "analysis.py"
        else -> "Terminal"
    }
    val output = card.output.orEmpty()
    val failed = card.isError || output.contains("Traceback") || output.contains("FAILED") ||
        Regex("""\b[0-9]+ failed\b|\bAssertionError\b|\bError:""").containsMatchIn(output)
    val clipboard = LocalClipboardManager.current

    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(13.dp)).background(Color(0xFF1C2130)),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 11.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            AssetIcon("terminal", Color(0xFFC0C7DA), Modifier.size(15.dp), contentDescription = null)
            Text(title, color = Color(0xFFC0C7DA), fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Spacer(Modifier.weight(1f))
            Text(
                text = if (failed) "失败" else "成功",
                color = if (failed) Color(0xFFFF9C9C) else Color(0xFF9DEBC9),
                fontSize = 12.sp,
            )
            Box(
                modifier = Modifier
                    .clip(RoundedCornerShape(6.dp))
                    .clickable {
                        val copied = rawScript.replaceFirst(Regex("""^\$ """), "")
                        val ok = runCatching { clipboard.setText(AnnotatedString(copied)) }.isSuccess
                        onCopyResult(ok)
                    }
                    .padding(horizontal = 3.dp, vertical = 2.dp),
                contentAlignment = Alignment.Center,
            ) {
                AssetIcon("copy", Color(0xFFC0C7DA), Modifier.size(14.dp), contentDescription = "复制代码")
            }
        }
        Box(Modifier.fillMaxWidth().height(1.dp).background(Color(0x16FFFFFF)))
        Box(
            Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState())
                .padding(horizontal = 12.dp, vertical = 10.dp),
        ) {
            Text(
                text = displayScript,
                color = Color(0xFFE2E9FE),
                fontSize = 12.sp,
                lineHeight = 20.sp,
                fontFamily = FontFamily.Monospace,
            )
        }
        if (output.isNotEmpty()) {
            Box(Modifier.fillMaxWidth().height(1.dp).background(Color(0x22FFFFFF)))
            Text(
                text = output,
                modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 9.dp),
                color = Color(0xFF9DEBC9),
                fontSize = 12.sp,
                lineHeight = 20.sp,
                fontFamily = FontFamily.Monospace,
            )
        }
    }
}

@Composable
private fun SkillDetail(card: ChatToolCardUi, palette: ChatEventPalette) {
    val args = parseJsonObject(card.arguments)
    val rawSkill = args.stringField("skill", "skill_name", "skillName", "name") ?: card.name.ifBlank { "skill" }
    val skillLine = if (rawSkill.startsWith("/")) rawSkill else "/$rawSkill"
    val description = args.rawStringField("description", "instructions", "content", "prompt")
        ?.trim()?.takeIf { it.isNotEmpty() }
        ?: card.output?.trim()?.takeIf { it.isNotEmpty() }
        ?: "已加载技能说明"
    Row(
        modifier = Modifier.fillMaxWidth().padding(top = 3.dp, bottom = 12.dp).height(IntrinsicSize.Min),
    ) {
        Box(Modifier.width(2.dp).fillMaxHeight().background(Color(0xFFD3C4FF)))
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f)) {
            Text(
                text = skillLine,
                color = if (palette.dark) palette.purple else Color(0xFF7951CC),
                fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold,
                fontFamily = FontFamily.Monospace,
            )
            Text(
                text = description,
                color = palette.insideColor,
                fontSize = 13.sp,
                lineHeight = 24.sp,
            )
        }
    }
}

@Composable
private fun DiffDetail(lines: List<ChatDiffLine>, palette: ChatEventPalette) {
    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(11.dp))
            .background(if (palette.dark) Color(0xFF1C2130) else Color(0xFFF6F7FB))
            .padding(vertical = 8.dp),
    ) {
        Column(
            Modifier
                .fillMaxWidth()
                .heightIn(max = 260.dp)
                .verticalScroll(rememberScrollState()),
        ) {
            lines.take(200).forEach { line ->
                val bg = when (line.kind) {
                    ChatDiffKind.ADDED -> Color(0xFFDFF8EE)
                    ChatDiffKind.REMOVED -> Color(0xFFFFE8EC)
                    ChatDiffKind.CONTEXT -> Color.Transparent
                }
                val fg = when (line.kind) {
                    ChatDiffKind.ADDED -> Color(0xFF148750)
                    ChatDiffKind.REMOVED -> Color(0xFFB02C50)
                    ChatDiffKind.CONTEXT -> palette.ink
                }
                Text(
                    text = line.text,
                    modifier = Modifier.fillMaxWidth().background(bg).padding(horizontal = 10.dp, vertical = 2.dp),
                    color = fg,
                    fontSize = 12.sp,
                    lineHeight = 20.sp,
                    fontFamily = FontFamily.Monospace,
                )
            }
        }
    }
}

private enum class McpTab(val label: String) {
    RESULT("查询结果"), INPUT("调用参数"), JSON("JSON"),
}

@Composable
private fun McpDetail(card: ChatToolCardUi, palette: ChatEventPalette) {
    val data = remember(card.name, card.arguments, card.output) { parseMcpData(card) }
    var tab by remember { mutableStateOf(McpTab.RESULT) }
    Column(Modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = data.callName,
                modifier = Modifier.weight(1f),
                color = palette.ink,
                fontSize = 13.sp,
                fontFamily = FontFamily.Monospace,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            val rowCount = data.table?.rows?.size
            if (rowCount != null) {
                Text(
                    text = "$rowCount 行",
                    color = palette.secondary,
                    fontSize = 12.sp,
                    modifier = Modifier.padding(start = 8.dp),
                )
            }
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            McpTab.entries.forEach { item ->
                val selected = item == tab
                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(8.dp))
                        .background(if (selected) palette.tint else Color.Transparent)
                        .clickable { tab = item }
                        .padding(horizontal = 10.dp, vertical = 4.dp),
                ) {
                    Text(
                        text = item.label,
                        color = if (selected) palette.primary else palette.secondary,
                        fontSize = 13.sp,
                        fontWeight = if (selected) FontWeight.Medium else FontWeight.Normal,
                    )
                }
            }
        }
        Box(Modifier.fillMaxWidth().padding(top = 10.dp).heightIn(min = 88.dp)) {
            when (tab) {
                McpTab.RESULT -> {
                    val table = data.table
                    if (table != null) {
                        Column(
                            Modifier.fillMaxWidth().heightIn(max = 240.dp).verticalScroll(rememberScrollState()),
                        ) {
                            McpDataTable(table, palette)
                        }
                    } else {
                        McpPre(data.outputPretty ?: data.rawOutput ?: "无结果", palette)
                    }
                }
                McpTab.INPUT -> McpPre(data.inputPretty, palette)
                McpTab.JSON -> McpPre(data.outputPretty ?: data.rawOutput ?: "", palette)
            }
        }
    }
}

@Composable
private fun McpPre(text: String, palette: ChatEventPalette) {
    Box(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(if (palette.dark) Color(0xFF1C2030) else Color(0xFFF4F6FA))
            .heightIn(max = 240.dp)
            .verticalScroll(rememberScrollState())
            .padding(11.dp),
    ) {
        Text(
            text = text,
            color = if (palette.dark) Color(0xFFC6CCDC) else Color(0xFF53596D),
            fontSize = 12.sp,
            lineHeight = 19.sp,
            fontFamily = FontFamily.Monospace,
        )
    }
}

@Composable
private fun McpDataTable(table: DataTableModel, palette: ChatEventPalette) {
    Column(Modifier.fillMaxWidth()) {
        Row(Modifier.fillMaxWidth().padding(vertical = 6.dp)) {
            table.columns.forEachIndexed { index, column ->
                Text(
                    text = displayTableColumn(column),
                    modifier = Modifier.weight(1f).padding(horizontal = 3.dp),
                    color = palette.muted,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium,
                    textAlign = if (index == 0) TextAlign.Start else TextAlign.End,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        table.rows.forEachIndexed { rowIndex, row ->
            Row(Modifier.fillMaxWidth().padding(vertical = 6.dp)) {
                table.columns.forEachIndexed { index, _ ->
                    val value = row.getOrNull(index).orEmpty()
                    val color = when {
                        index > 0 && value.startsWith("+") -> palette.green
                        index > 0 && value.startsWith("-") -> palette.red
                        else -> palette.ink
                    }
                    Text(
                        text = formatTableValue(value),
                        modifier = Modifier.weight(1f).padding(horizontal = 3.dp),
                        color = color,
                        fontSize = 13.sp,
                        fontFamily = if (rowIndex == 0) FontFamily.Default else FontFamily.Monospace,
                        textAlign = if (index == 0) TextAlign.Start else TextAlign.End,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            if (rowIndex != table.rows.lastIndex) {
                Box(Modifier.fillMaxWidth().height(1.dp).background(palette.line))
            }
        }
    }
}

private fun displayTableColumn(column: String): String = when (column.trim().lowercase()) {
    "day", "date" -> "日期"
    "new_users", "newusers", "users" -> "本期新增"
    "prev", "previous", "prev_users", "before" -> "上期同期"
    "change", "diff", "delta" -> "变化"
    else -> column
}

private fun formatTableValue(value: String): String =
    value.toLongOrNull()?.let { String.format(Locale.US, "%,d", it) } ?: value

@Composable
private fun WebDetail(card: ChatToolCardUi, presentation: ChatToolPresentation, palette: ChatEventPalette) {
    val args = parseJsonObject(card.arguments)
    val query = args.stringField("query", "q", "search", "keywords")
        ?: card.arguments.trim().takeIf { it.isNotEmpty() && !it.startsWith("{") }
    val sources = presentation.sources
    val uriHandler = LocalUriHandler.current
    Column(Modifier.fillMaxWidth()) {
        if (query != null) {
            SelectionPanel(palette) {
                Text("搜索词　$query", color = palette.ink, fontSize = 13.sp)
            }
        }
        if (sources.isNotEmpty()) {
            Column(Modifier.fillMaxWidth().padding(top = if (query != null) 2.dp else 0.dp)) {
                sources.forEach { source ->
                    WebSourceRow(source, palette) {
                        runCatching { uriHandler.openUri(source.url) }
                    }
                }
            }
        } else if (!card.output.isNullOrBlank()) {
            SelectionPanel(palette) {
                SelectionPre(card.output, palette, modifier = Modifier.padding(top = 0.dp))
            }
        } else {
            Text("暂无来源", color = palette.secondary, fontSize = 13.sp)
        }
    }
}

@Composable
private fun WebSourceRow(source: WebSource, palette: ChatEventPalette, onClick: () -> Unit) {
    Column(Modifier.fillMaxWidth().clickable(onClick = onClick)) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 1.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(9.dp),
        ) {
            WebFavicon(source, 22.dp)
            Column(Modifier.weight(1f)) {
                Text(
                    text = source.title,
                    color = palette.text,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = source.domain,
                    color = palette.muted,
                    fontSize = 12.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            EventChevron(false, palette)
        }
        Box(Modifier.fillMaxWidth().height(1.dp).background(palette.line))
    }
}

@Composable
private fun WebFaviconRow(sources: List<WebSource>) {
    Row(
        modifier = Modifier.padding(start = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(1.dp),
    ) {
        sources.forEach { source ->
            WebFavicon(source, 20.dp, border = true)
        }
    }
}

@Composable
private fun WebFavicon(source: WebSource, size: Dp, border: Boolean = false) {
    val colors = listOf(
        Color(0xFF252731),
        Color(0xFFCB7456),
        Color(0xFF5565DA),
        Color(0xFF079E78),
        Color(0xFFD98B2B),
        Color(0xFF8654DA),
    )
    val color = colors[(source.domain.hashCode() and Int.MAX_VALUE) % colors.size]
    val letter = (source.title.trim().firstOrNull() ?: source.domain.firstOrNull() ?: '?')
        .uppercaseChar().toString()
    val base = Modifier.size(size)
    val withBorder = if (border) base.border(2.dp, Color.White, CircleShape) else base
    Box(
        modifier = withBorder.clip(CircleShape).background(color),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = letter,
            color = Color.White,
            fontSize = (size.value * 0.48f).sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
        )
    }
}
