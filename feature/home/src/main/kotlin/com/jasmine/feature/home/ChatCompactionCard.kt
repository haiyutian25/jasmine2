package com.jasmine.feature.home

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.jasmine.domain.model.ChatCompaction
import com.jasmine.domain.model.ChatCompactionPhase
import com.jasmine.domain.model.ChatCompactionReason
import kotlin.math.roundToLong

private val ChatCompactionPhase.titleRes: Int get() = when (this) {
    ChatCompactionPhase.STARTED, ChatCompactionPhase.PROGRESS -> R.string.compaction_running
    ChatCompactionPhase.RETRYING -> R.string.compaction_retrying
    ChatCompactionPhase.COMPLETED -> R.string.compaction_completed
    ChatCompactionPhase.FAILED -> R.string.compaction_failed
    ChatCompactionPhase.CANCELLED -> R.string.compaction_cancelled
}

private val ChatCompactionPhase.status: ToolStatus get() = when (this) {
    ChatCompactionPhase.STARTED, ChatCompactionPhase.PROGRESS, ChatCompactionPhase.RETRYING -> ToolStatus.RUNNING
    ChatCompactionPhase.COMPLETED -> ToolStatus.SUCCEEDED
    ChatCompactionPhase.FAILED -> ToolStatus.FAILED
    ChatCompactionPhase.CANCELLED -> ToolStatus.CANCELLED
}

@Composable
private fun tokenCount(tokens: Long, compact: Boolean = true): String = pluralStringResource(
    R.plurals.compaction_tokens,
    tokens.coerceAtMost(Int.MAX_VALUE.toLong()).toInt(),
    if (compact) formatCompactTokens(tokens) else tokens.toString(),
)

@Composable
private fun ChatCompaction.statusText(): String = when (phase) {
    ChatCompactionPhase.STARTED ->
        pluralStringResource(R.plurals.compaction_organizing, beforeMessages, beforeMessages)
    ChatCompactionPhase.PROGRESS -> stringResource(
        R.string.compaction_progress,
        pluralStringResource(R.plurals.compaction_characters, summaryChars, summaryChars),
    )
    ChatCompactionPhase.RETRYING -> stringResource(R.string.compaction_retry, retries)
    ChatCompactionPhase.CANCELLED, ChatCompactionPhase.FAILED -> stringResource(R.string.compaction_history_kept)
    ChatCompactionPhase.COMPLETED -> {
        val after = afterTokens
        when {
            after == null -> stringResource(R.string.compaction_summary_ready)
            after < beforeTokens -> stringResource(R.string.compaction_saved, tokenCount(beforeTokens - after))
            after > beforeTokens -> stringResource(R.string.compaction_increased, tokenCount(after - beforeTokens))
            else -> stringResource(R.string.compaction_unchanged)
        }
    }
}

/** 圆环表示模型仍在工作，横条只比较窗口占用，不估算摘要完成进度。 */
@Composable
internal fun ChatCompactionCard(card: ChatCompactionUi, onExpand: () -> Unit = {}) {
    val event = card.snapshot
    val capacity = event.contextSize?.takeIf { it > 0 }
    val after = event.afterTokens?.takeIf { event.phase == ChatCompactionPhase.COMPLETED }
    val scale = if (capacity == null && after == null) {
        null
    } else {
        maxOf(capacity ?: 1L, event.beforeTokens, after ?: 0L)
    }
    val colors = MaterialTheme.colorScheme
    val status = event.phase.status
    val running = status == ToolStatus.RUNNING
    val accent = when (event.phase) {
        ChatCompactionPhase.FAILED -> colors.error
        ChatCompactionPhase.CANCELLED -> colors.onSurfaceVariant
        else -> colors.primary
    }
    val shape = RoundedCornerShape(18.dp)
    var expanded by rememberSaveable(event.id) { mutableStateOf(false) }
    Column(
        Modifier.fillMaxWidth().clip(shape).background(colors.surface)
            .border(1.dp, colors.outlineVariant, shape),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth()
                .clickable {
                    if (!expanded) onExpand()
                    expanded = !expanded
                }
                .padding(horizontal = 12.dp, vertical = 11.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Box(
                modifier = Modifier.size(34.dp).background(accent.copy(alpha = 0.1f), CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                if (running) {
                    CircularProgressIndicator(modifier = Modifier.size(34.dp), color = accent, strokeWidth = 1.5.dp)
                } else {
                    Text(
                        text = when (status) {
                            ToolStatus.FAILED -> "✕"
                            ToolStatus.CANCELLED -> "–"
                            else -> "✓"
                        },
                        color = accent,
                        fontSize = 15.sp,
                    )
                }
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = stringResource(event.phase.titleRes),
                    fontSize = 15.sp,
                    lineHeight = 20.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = colors.onSurface,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = event.statusText(),
                    fontSize = 13.sp,
                    lineHeight = 18.sp,
                    color = if (status == ToolStatus.SUCCEEDED) colors.onSurface.copy(alpha = 0.7f) else accent,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            val angle by animateFloatAsState(if (expanded) 180f else 0f, label = "compaction-details")
            Icon(
                imageVector = Icons.Filled.KeyboardArrowDown,
                contentDescription = null,
                tint = colors.onSurfaceVariant,
                modifier = Modifier.size(19.dp).rotate(angle),
            )
        }
        Column(
            modifier = Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, bottom = 12.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            UsageBar(
                stringResource(R.string.compaction_before),
                event.beforeTokens,
                scale,
                capacity,
                if (after == null) accent else colors.secondary,
            )
            if (after != null) {
                UsageBar(stringResource(R.string.compaction_after), after, scale, capacity, accent)
            }
        }
        AnimatedVisibility(visible = expanded) {
            Column(
                modifier = Modifier.fillMaxWidth().padding(start = 14.dp, end = 14.dp, bottom = 12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                HorizontalDivider(color = colors.outlineVariant)
                CompactionDetails(event, capacity)
            }
        }
    }
}

@Composable
private fun UsageBar(label: String, tokens: Long, scale: Long?, capacity: Long?, color: Color) {
    val colors = MaterialTheme.colorScheme
    val percent = contextCategoryPercent(tokens, capacity)
    val percentText = when {
        percent == null -> ""
        percent > 0.0 && percent < 1.0 -> " · <1%"
        else -> " · ${percent.roundToLong()}%"
    }
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(label, color = colors.onSurface, fontSize = 12.sp, lineHeight = 16.sp)
            Text(
                text = tokenCount(tokens) + percentText,
                modifier = Modifier.weight(1f),
                textAlign = TextAlign.End,
                color = colors.onSurface,
                fontSize = 12.sp,
                lineHeight = 16.sp,
            )
        }
        if (scale != null) {
            val fraction = (tokens.toFloat() / scale).coerceIn(0f, 1f)
            Box(Modifier.fillMaxWidth().height(7.dp).clip(CircleShape).background(colors.surfaceVariant)) {
                Box(Modifier.fillMaxWidth(fraction).height(7.dp).background(color, CircleShape))
            }
        }
    }
}

@Composable
private fun CompactionDetails(event: ChatCompaction, capacity: Long?) {
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        val reason = when (event.reason) {
            ChatCompactionReason.BUDGET -> R.string.compaction_budget
            ChatCompactionReason.CONTEXT_LIMIT -> R.string.compaction_context_limit
            ChatCompactionReason.POST_TURN -> R.string.compaction_post_turn
        }
        DetailRow(stringResource(R.string.compaction_reason), stringResource(reason))
        if (capacity != null) {
            DetailRow(stringResource(R.string.compaction_window), tokenCount(capacity, compact = false))
        }
        val messages = event.afterMessages?.let {
            stringResource(R.string.compaction_message_change, event.beforeMessages, it)
        } ?: stringResource(R.string.compaction_message_count, event.beforeMessages)
        DetailRow(stringResource(R.string.compaction_messages), messages)
        if (event.summaryChars > 0) {
            DetailRow(
                stringResource(R.string.compaction_length),
                pluralStringResource(R.plurals.compaction_characters, event.summaryChars, event.summaryChars),
            )
        }
        if (event.retries > 0) {
            DetailRow(
                stringResource(R.string.compaction_retries),
                stringResource(R.string.compaction_retry_count, event.retries),
            )
        }
        Text(
            text = stringResource(R.string.compaction_note),
            color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.68f),
            fontSize = 12.sp,
            lineHeight = 18.sp,
        )
    }
}

@Composable
private fun DetailRow(name: String, value: String) {
    val color = MaterialTheme.colorScheme.onSurface
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(name, modifier = Modifier.weight(0.4f), color = color.copy(alpha = 0.68f), fontSize = 13.sp)
        Text(value, modifier = Modifier.weight(0.6f), color = color, fontSize = 13.sp, textAlign = TextAlign.End)
    }
}
