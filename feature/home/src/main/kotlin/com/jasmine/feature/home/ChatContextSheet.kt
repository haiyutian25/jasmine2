package com.jasmine.feature.home

import androidx.annotation.StringRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.jasmine.domain.model.ChatCompactionSettings
import com.jasmine.domain.model.ChatContextUsage
import com.jasmine.domain.model.ChatUsageByCategory
import java.util.Locale
import kotlin.math.roundToInt

/** 原型五类分类的颜色与顺序（系统提示词 / 工具及子智能体 / 对话消息 / 连接器及 MCP / 技能）。 */
internal data class ContextCategoryStyle(
    @StringRes val label: Int,
    val color: Color,
    val tokens: Long,
)

internal fun contextCategoryStyles(category: ChatUsageByCategory?): List<ContextCategoryStyle> {
    val usage = category ?: ChatUsageByCategory()
    return listOf(
        ContextCategoryStyle(R.string.context_system, Color(0xFF8B5CF6), usage.systemPrompt),
        ContextCategoryStyle(R.string.context_tools, Color(0xFFF59E0B), usage.tools),
        ContextCategoryStyle(R.string.context_messages, Color(0xFF3B82F6), usage.conversation),
        ContextCategoryStyle(R.string.context_connectors, Color(0xFF06B6D4), usage.mcp),
        ContextCategoryStyle(R.string.context_skills, Color(0xFFA855F7), usage.skills),
    )
}

/** 上下文已用百分比（向上/四舍五入到整数，与原型 `32%` 一致）。 */
internal fun contextUsagePercent(usage: ChatContextUsage?, fallbackSize: Long?): Int? {
    val size = usage?.contextSize ?: fallbackSize ?: return null
    if (size <= 0) return null
    val used = usage?.lastTokens ?: 0L
    return ((used.toDouble() / size.toDouble()) * 100.0).roundToInt().coerceIn(0, 100)
}

/** 紧凑 token 文本：64K / 200K / 1M（保留一位小数并去掉尾零）。 */
internal fun formatCompactTokens(tokens: Long): String {
    if (tokens >= 1_000_000L) return trimDecimal(tokens.toDouble() / 1_000_000.0) + "M"
    if (tokens >= 1_000L) return trimDecimal(tokens.toDouble() / 1_000.0) + "K"
    return tokens.toString()
}

/** 分类行 token：固定一位小数（3.2K / 21.2K / 1.0M）。 */
internal fun formatCategoryTokens(tokens: Long): String {
    if (tokens >= 1_000_000L) return fixedOne(tokens.toDouble() / 1_000_000.0) + "M"
    return fixedOne(tokens.toDouble() / 1_000.0) + "K"
}

private fun fixedOne(value: Double): String = String.format(Locale.US, "%.1f", value)

private fun trimDecimal(value: Double): String {
    val text = fixedOne(value)
    return if (text.endsWith(".0")) text.dropLast(2) else text
}

/** 分类占上下文总容量百分比（固定一位小数；容量未知时 null）。 */
internal fun contextCategoryPercent(tokens: Long, size: Long?): Double? {
    if (size == null || size <= 0) return null
    return tokens.toDouble() / size.toDouble() * 100.0
}

/** 上下文用量弹窗：总用量、进度分条与五类明细。 */
@Composable
internal fun ChatContextSheetContent(
    usage: ChatContextUsage?,
    fallbackSize: Long?,
    settings: ChatCompactionSettings,
    canCompact: Boolean,
    onCompact: () -> Unit,
    onManage: () -> Unit,
) {
    Column(
        modifier = Modifier.fillMaxWidth().verticalScroll(rememberScrollState())
            .padding(start = 16.dp, end = 16.dp, bottom = 16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        ContextUsageDetails(usage, fallbackSize)
        val post = settings.postTurnCompactThresholdPercent
        val window = fallbackSize ?: usage?.contextSize
        val trigger = settings.triggerLabel(window)
        val postHint = when {
            post == 0 -> null
            window == null -> stringResource(R.string.context_post_no_window)
            else -> stringResource(R.string.context_post_summary, post)
        }
        Text(
            listOfNotNull(trigger, postHint).joinToString("\n"),
            modifier = Modifier.padding(vertical = 12.dp),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
        Button(onClick = onCompact, enabled = canCompact, modifier = Modifier.fillMaxWidth()) {
            Text(stringResource(R.string.context_compact_now))
        }
        Text(
            stringResource(if (canCompact) R.string.context_manual_hint else R.string.context_unavailable),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
        TextButton(onClick = onManage) { Text(stringResource(R.string.context_settings)) }
    }
}

@Composable
private fun ContextUsageDetails(
    usage: ChatContextUsage?,
    fallbackSize: Long?,
) {
    val colorScheme = MaterialTheme.colorScheme
    val card = colorScheme.surface
    val ink = colorScheme.onSurface
    val sub = colorScheme.onSurfaceVariant
    val line = colorScheme.outlineVariant
    val size = usage?.contextSize ?: fallbackSize
    val category = usage?.usageByCategory
    val totalTokens = category?.total?.takeIf { it > 0 } ?: usage?.lastTokens ?: 0L
    val percent = contextUsagePercent(usage, fallbackSize)
    val remaining = size?.let { (it - totalTokens).coerceAtLeast(0L) }
    val styles = contextCategoryStyles(category)

    Column(Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(bottom = 12.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            val title = if (usage?.isEstimated == true) R.string.context_estimated else R.string.context_usage
            Text(stringResource(title), color = sub, fontSize = 13.sp)
            Row(verticalAlignment = Alignment.Bottom) {
                Text(
                    text = formatCompactTokens(totalTokens),
                    color = ink,
                    fontSize = 30.sp,
                    fontWeight = FontWeight.Bold,
                )
                if (size != null) {
                    Text(
                        text = " / ${formatCompactTokens(size)}",
                        color = sub,
                        fontSize = 16.sp,
                        modifier = Modifier.padding(bottom = 4.dp),
                    )
                }
            }
            Text(
                text = if (size != null && percent != null) {
                    stringResource(R.string.context_remaining, percent, formatCompactTokens(remaining ?: 0L))
                } else {
                    stringResource(R.string.context_no_size)
                },
                color = sub,
                fontSize = 13.sp,
                textAlign = TextAlign.Center,
            )
        }

        if (usage?.isEstimated == true) {
            if (percent != null) {
                Box(Modifier.fillMaxWidth().height(10.dp).clip(CircleShape).background(line)) {
                    Box(Modifier.fillMaxWidth(percent / 100f).height(10.dp).background(colorScheme.primary))
                }
            }
            Text(
                stringResource(R.string.context_pending_usage),
                color = sub,
                fontSize = 13.sp,
                modifier = Modifier.align(Alignment.CenterHorizontally).padding(top = 12.dp),
            )
            return@Column
        }
        // 分类占比条：每段宽度 = 分类 token / 上下文容量（与原型 meter 一致）
        Canvas(
            modifier = Modifier
                .fillMaxWidth()
                .height(10.dp)
                .clip(RoundedCornerShape(99.dp))
                .background(line),
        ) {
            val denominator = size?.takeIf { it > 0 }?.toDouble() ?: return@Canvas
            var left = 0f
            styles.forEach { style ->
                val fraction = (style.tokens.toDouble() / denominator).coerceIn(0.0, 1.0)
                val width = (fraction * this.size.width).toFloat()
                if (width > 0f) {
                    drawRect(
                        color = style.color,
                        topLeft = Offset(left.coerceAtMost(this.size.width), 0f),
                        size = Size(width.coerceAtMost(this.size.width - left).coerceAtLeast(0f), this.size.height),
                    )
                    left += width
                }
            }
        }

        Spacer(Modifier.height(12.dp))
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(22.dp))
                .background(card),
            verticalArrangement = Arrangement.spacedBy(3.dp),
        ) {
            styles.forEach { style ->
                val categoryPercent = contextCategoryPercent(style.tokens, size)
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(card)
                        .padding(horizontal = 16.dp, vertical = 13.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(10.dp)
                            .clip(CircleShape)
                            .background(style.color),
                    )
                    Text(
                        text = stringResource(style.label),
                        color = ink,
                        fontSize = 15.sp,
                        modifier = Modifier.weight(1f),
                    )
                    Text(
                        text = formatCategoryTokens(style.tokens),
                        color = ink,
                        fontSize = 15.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = categoryPercent?.let { fixedOne(it) + "%" } ?: "--",
                        color = sub,
                        fontSize = 13.sp,
                        textAlign = TextAlign.End,
                        modifier = Modifier.width(52.dp),
                    )
                }
            }
        }
    }
}
