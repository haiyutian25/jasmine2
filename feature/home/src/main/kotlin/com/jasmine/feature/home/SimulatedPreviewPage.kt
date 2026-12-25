package com.jasmine.feature.home

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay

private val SuccessGreen = Color(0xFF2E9D5B)
private val DiffAdd = Color(0xFF2EA043)
private val DiffDel = Color(0xFFF85149)
private val TerminalBg = Color(0xFF161616)
private val TerminalFg = Color(0xFFE8E8E8)

/**
 * 模拟预览：展示尚未接入真实数据的附件标签、联网搜索、终端命令与 diff 修改卡片，
 * 交互与动画对应聊天输入框演示页面，方便在设置里直接查看效果。
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun SimulatedPreviewPage() {
    val colorScheme = MaterialTheme.colorScheme
    val background = colorScheme.background
    val boxColor = colorScheme.surfaceContainerHigh
    val lineColor = colorScheme.outlineVariant
    val fgColor = colorScheme.onSurface
    val mutedColor = colorScheme.onSurfaceVariant
    var replay by remember { mutableIntStateOf(0) }
    var chips by remember { mutableStateOf(listOf("照片", "拍照", "文件")) }

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
        SettingsHeader(title = stringResource(R.string.settings_preview))
        Column(
            modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = "交互卡片预览",
                    style = MaterialTheme.typography.titleMedium,
                    color = fgColor,
                    modifier = Modifier.weight(1f),
                )
                TextButton(onClick = {
                    chips = listOf("照片", "拍照", "文件")
                    replay++
                }) { Text("重播") }
            }

            Text("附件标签", color = mutedColor, style = MaterialTheme.typography.labelLarge)
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(boxColor, RoundedCornerShape(28.dp))
                    .border(1.dp, lineColor, RoundedCornerShape(28.dp))
                    .padding(8.dp),
            ) {
                FlowRow(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    chips.forEachIndexed { index, name ->
                        Box(
                            modifier = Modifier
                                .clip(RoundedCornerShape(12.dp))
                                .background(background)
                                .border(1.dp, lineColor, RoundedCornerShape(12.dp))
                                .clickable {
                                    chips = chips.filterIndexed { i, _ -> i != index }
                                }
                                .padding(horizontal = 10.dp, vertical = 4.dp),
                        ) {
                            Text("$name ✕", color = fgColor, fontSize = 14.sp)
                        }
                    }
                }
                if (chips.isEmpty()) {
                    Text(
                        text = "标签已全部移除，点右上角「重播」恢复",
                        color = mutedColor,
                        fontSize = 14.sp,
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                    )
                }
                Row(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    AssetIcon("plus", fgColor, Modifier.size(20.dp))
                    Text("有问题，尽管问", color = mutedColor, fontSize = 16.sp)
                }
            }

            ThinkPreviewCard(replay, fgColor, mutedColor, lineColor)
            ToolPreviewCard(
                replay = replay,
                fgColor = fgColor,
                mutedColor = mutedColor,
                lineColor = lineColor,
                iconName = "tool",
                titleRunning = "正在调用工具 · read_file",
                titleDone = "工具 · read_file",
                initialBody = "{ \"path\": \"input.css\" }",
                resultSuffix = "\n→ 读取了 12 行",
                durationMs = 1400,
            )
            ToolPreviewCard(
                replay = replay,
                fgColor = fgColor,
                mutedColor = mutedColor,
                lineColor = lineColor,
                iconName = "mcp",
                titleRunning = "正在调用 github · search_code",
                titleDone = "github · search_code",
                initialBody = "服务器: github\n{ \"query\": \"input box\" }",
                resultSuffix = "\n→ 找到 3 条结果",
                badge = "MCP",
                durationMs = 1700,
            )
            SearchPreviewCard(replay, fgColor, mutedColor, lineColor, boxColor)
            TerminalPreviewCard(replay, fgColor, mutedColor, lineColor)
            DiffPreviewCard(replay, fgColor, mutedColor, lineColor)
        }
    }
}

@Composable
private fun PreviewLeftRule(lineColor: Color, content: @Composable () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(top = 6.dp).height(IntrinsicSize.Min)) {
        Box(Modifier.width(2.dp).fillMaxHeight().background(lineColor))
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f)) { content() }
    }
}

@Composable
private fun PreviewCardShell(
    running: Boolean,
    title: String,
    fgColor: Color,
    mutedColor: Color,
    lineColor: Color,
    iconName: String,
    iconTint: Color,
    expanded: Boolean,
    onToggle: () -> Unit,
    iconSpinning: Boolean = false,
    badge: String? = null,
    trailing: @Composable () -> Unit,
    content: @Composable () -> Unit,
) {
    Column(
        modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = onToggle,
                ),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            val rotation = if (iconSpinning) {
                val t = rememberInfiniteTransition(label = "card-spin")
                val angle by t.animateFloat(
                    initialValue = 0f,
                    targetValue = 360f,
                    animationSpec = infiniteRepeatable(tween(1800, easing = LinearEasing)),
                    label = "angle",
                )
                angle
            } else {
                0f
            }
            AssetIcon(
                name = iconName,
                tint = iconTint,
                modifier = Modifier.size(17.dp).graphicsLayer { rotationZ = rotation },
            )
            if (running) {
                PreviewShimmer(title, mutedColor, fgColor, Modifier.weight(1f))
            } else {
                Text(title, color = fgColor, fontSize = 14.sp, modifier = Modifier.weight(1f))
            }
            if (badge != null) {
                Box(
                    modifier = Modifier
                        .border(1.dp, lineColor, RoundedCornerShape(6.dp))
                        .padding(horizontal = 5.dp),
                ) {
                    Text(badge, color = mutedColor, fontSize = 11.sp)
                }
            }
            trailing()
        }
        if (expanded) {
            content()
        }
    }
}

@Composable
private fun PreviewShimmer(
    text: String,
    mutedColor: Color,
    fgColor: Color,
    modifier: Modifier = Modifier,
) {
    val transition = rememberInfiniteTransition(label = "preview-shimmer")
    val phase by transition.animateFloat(
        initialValue = -1f,
        targetValue = 2f,
        animationSpec = infiniteRepeatable(tween(1600, easing = LinearEasing)),
        label = "phase",
    )
    val brush = Brush.linearGradient(
        colors = listOf(mutedColor, fgColor, mutedColor),
        start = Offset(phase * 300f, 0f),
        end = Offset(phase * 300f + 120f, 0f),
    )
    Text(text = text, modifier = modifier, style = TextStyle(fontSize = 14.sp, brush = brush))
}

@Composable
private fun RunningSpinner(fgColor: Color, lineColor: Color) {
    CircularProgressIndicator(
        modifier = Modifier.size(12.dp),
        color = fgColor,
        strokeWidth = 2.dp,
        trackColor = lineColor,
    )
}

@Composable
private fun DoneMark() {
    Text("✓", color = SuccessGreen, fontSize = 14.sp)
}

@Composable
private fun PreviewAtomIcon(running: Boolean, tint: Color) {
    val rotation = if (running) {
        val transition = rememberInfiniteTransition(label = "preview-atom")
        val angle by transition.animateFloat(
            initialValue = 0f,
            targetValue = 360f,
            animationSpec = infiniteRepeatable(tween(2000, easing = LinearEasing)),
            label = "angle",
        )
        angle
    } else {
        0f
    }
    AssetIcon(
        name = "atom",
        tint = tint,
        modifier = Modifier.size(18.dp).graphicsLayer { rotationZ = rotation },
    )
}

@Composable
private fun ThinkPreviewCard(
    replay: Int,
    fgColor: Color,
    mutedColor: Color,
    lineColor: Color,
) {
    val thought = "用户想看完整的处理过程。先查找输入框样式，再修改圆角，最后说明改了什么。"
    var chars by remember(replay) { mutableIntStateOf(0) }
    var seconds by remember(replay) { mutableIntStateOf(0) }
    var expanded by remember(replay) { mutableStateOf(true) }
    LaunchedEffect(replay) {
        chars = 0
        seconds = 0
        delay(400)
        for (index in thought.indices) {
            chars = index + 1
            delay(40)
        }
        seconds = ((400 + thought.length * 40) / 1000).coerceAtLeast(1)
    }
    LaunchedEffect(seconds, replay) {
        if (seconds > 0) {
            delay(500)
            expanded = false
        }
    }
    val running = seconds == 0
    Column {
        Row(
            modifier = Modifier
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                ) { expanded = !expanded }
                .padding(vertical = 2.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            PreviewAtomIcon(running = running, tint = if (running) fgColor else mutedColor)
            if (running) {
                PreviewShimmer("思考中…", mutedColor, fgColor)
            } else {
                Text("已思考 $seconds 秒", color = mutedColor, fontSize = 14.sp)
            }
        }
        if (expanded) {
            Row(Modifier.padding(top = 6.dp).height(IntrinsicSize.Min)) {
                Box(Modifier.width(2.dp).fillMaxHeight().background(lineColor))
                Spacer(Modifier.width(10.dp))
                Text(
                    text = thought.take(chars),
                    color = mutedColor,
                    fontSize = 14.sp,
                    lineHeight = 21.sp,
                    modifier = Modifier.weight(1f),
                )
            }
        }
    }
}

@Composable
private fun ToolPreviewCard(
    replay: Int,
    fgColor: Color,
    mutedColor: Color,
    lineColor: Color,
    iconName: String,
    titleRunning: String,
    titleDone: String,
    initialBody: String,
    resultSuffix: String,
    durationMs: Long,
    badge: String? = null,
) {
    var done by remember(replay) { mutableStateOf(false) }
    var expanded by remember(replay) { mutableStateOf(true) }
    LaunchedEffect(replay) {
        done = false
        delay(400 + durationMs)
        done = true
    }
    LaunchedEffect(done, replay) {
        if (done) {
            delay(500)
            expanded = false
        }
    }
    PreviewCardShell(
        running = !done,
        title = if (done) titleDone else titleRunning,
        fgColor = fgColor,
        mutedColor = mutedColor,
        lineColor = lineColor,
        iconName = iconName,
        iconTint = if (done) mutedColor else fgColor,
        expanded = expanded,
        onToggle = { expanded = !expanded },
        badge = badge,
        trailing = {
            if (!done) RunningSpinner(fgColor, lineColor) else DoneMark()
        },
    ) {
        PreviewLeftRule(lineColor) {
            Text(
                text = initialBody + if (done) resultSuffix else "",
                color = fgColor,
                fontSize = 13.sp,
                lineHeight = 20.sp,
                fontFamily = FontFamily.Monospace,
            )
        }
    }
}

@Composable
private fun SearchPreviewCard(
    replay: Int,
    fgColor: Color,
    mutedColor: Color,
    lineColor: Color,
    boxColor: Color,
) {
    // phase 0 搜索中；1..3 已读到的网页数；4 完成
    var phase by remember(replay) { mutableIntStateOf(0) }
    var expanded by remember(replay) { mutableStateOf(true) }
    LaunchedEffect(replay) {
        phase = 0
        delay(700)
        for (count in 1..3) {
            phase = count
            delay(600)
        }
        phase = 4
    }
    LaunchedEffect(phase, replay) {
        if (phase >= 4) {
            delay(500)
            expanded = false
        }
    }
    val sites = listOf(
        "MDN：textarea 元素" to "developer.mozilla.org/en-US/docs/Web/HTML/Element/textarea",
        "MDN：VisualViewport（键盘适配）" to "developer.mozilla.org/en-US/docs/Web/API/VisualViewport",
        "Material Design 3：文本框" to "m3.material.io/components/text-fields/overview",
    )
    val running = phase < 4
    PreviewCardShell(
        running = running,
        title = if (running) "正在阅读 ${phase.coerceAtLeast(1)} 个网页…" else "已搜索到 3 个网页",
        fgColor = fgColor,
        mutedColor = mutedColor,
        lineColor = lineColor,
        iconName = "globe",
        iconTint = if (running) fgColor else mutedColor,
        expanded = expanded,
        onToggle = { expanded = !expanded },
        iconSpinning = running,
        trailing = {
            if (running) RunningSpinner(fgColor, lineColor) else DoneMark()
        },
    ) {
        PreviewLeftRule(lineColor) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("搜索：聊天输入框 设计", color = mutedColor, fontSize = 14.sp)
                sites.forEachIndexed { index, (title, url) ->
                    if (index < phase) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Box(
                                modifier = Modifier.size(18.dp).background(boxColor, CircleShape),
                                contentAlignment = Alignment.Center,
                            ) {
                                Text((index + 1).toString(), color = mutedColor, fontSize = 11.sp, textAlign = TextAlign.Center)
                            }
                            Column(Modifier.weight(1f)) {
                                Text(
                                    text = title,
                                    color = fgColor,
                                    fontSize = 14.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Text(
                                    text = url,
                                    color = mutedColor,
                                    fontSize = 12.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun TerminalPreviewCard(
    replay: Int,
    fgColor: Color,
    mutedColor: Color,
    lineColor: Color,
) {
    val command = "grep -n \"radius\" input.css"
    var typed by remember(replay) { mutableStateOf("") }
    var phase by remember(replay) { mutableIntStateOf(0) }
    var expanded by remember(replay) { mutableStateOf(true) }
    LaunchedEffect(replay) {
        typed = ""
        phase = 0
        delay(400)
        for (index in command.indices) {
            typed = command.substring(0, index + 1)
            delay(60)
        }
        phase = 1
        delay(900)
        phase = 2
    }
    LaunchedEffect(phase, replay) {
        if (phase >= 2) {
            delay(500)
            expanded = false
        }
    }
    val running = phase < 2
    PreviewCardShell(
        running = running,
        title = when (phase) {
            0 -> "正在输入命令…"
            1 -> "正在执行命令…"
            else -> "已运行命令"
        },
        fgColor = fgColor,
        mutedColor = mutedColor,
        lineColor = lineColor,
        iconName = "terminal",
        iconTint = if (running) fgColor else mutedColor,
        expanded = expanded,
        onToggle = { expanded = !expanded },
        trailing = {
            if (running) RunningSpinner(fgColor, lineColor) else DoneMark()
        },
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .background(TerminalBg, RoundedCornerShape(8.dp))
                .padding(horizontal = 10.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = "$ $typed",
                    color = TerminalFg,
                    fontSize = 13.sp,
                    lineHeight = 20.sp,
                    fontFamily = FontFamily.Monospace,
                )
                if (phase == 0) {
                    val blink = rememberInfiniteTransition(label = "cursor-blink")
                    val alpha by blink.animateFloat(
                        initialValue = 1f,
                        targetValue = 0f,
                        animationSpec = infiniteRepeatable(tween(500, easing = LinearEasing), RepeatMode.Reverse),
                        label = "blink",
                    )
                    Spacer(Modifier.width(2.dp))
                    Box(
                        Modifier
                            .size(width = 7.dp, height = 14.dp)
                            .alpha(alpha)
                            .background(TerminalFg),
                    )
                }
            }
            if (phase >= 2) {
                Text(
                    text = "2:  border-radius: 16px;",
                    color = TerminalFg,
                    fontSize = 13.sp,
                    lineHeight = 20.sp,
                    fontFamily = FontFamily.Monospace,
                )
            }
        }
    }
}

@Composable
private fun DiffPreviewCard(
    replay: Int,
    fgColor: Color,
    mutedColor: Color,
    lineColor: Color,
) {
    val rows = listOf(
        DiffRow("1", "1", "  .box {", DiffKind.PLAIN),
        DiffRow("2", "", "-   border-radius: 16px;", DiffKind.DEL),
        DiffRow("", "2", "+   border-radius: 28px;", DiffKind.ADD),
        DiffRow("", "3", "+   padding: 8px;", DiffKind.ADD),
        DiffRow("3", "4", "  }", DiffKind.PLAIN),
    )
    var visible by remember(replay) { mutableIntStateOf(0) }
    var expanded by remember(replay) { mutableStateOf(true) }
    val done = visible >= rows.size
    LaunchedEffect(replay) {
        visible = 0
        delay(600)
        for (count in 1..rows.size) {
            visible = count
            delay(380)
        }
    }
    LaunchedEffect(done, replay) {
        if (done) {
            delay(500)
            expanded = false
        }
    }
    PreviewCardShell(
        running = !done,
        title = if (done) "已修改 input.css" else "正在修改 input.css",
        fgColor = fgColor,
        mutedColor = mutedColor,
        lineColor = lineColor,
        iconName = "edit",
        iconTint = if (done) mutedColor else fgColor,
        expanded = expanded,
        onToggle = { expanded = !expanded },
        trailing = {
            if (!done) {
                RunningSpinner(fgColor, lineColor)
            } else {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text("+2", color = SuccessGreen, fontSize = 11.sp)
                    Text("−1", color = DiffDel, fontSize = 11.sp)
                    DoneMark()
                }
            }
        },
    ) {
        Column(Modifier.fillMaxWidth()) {
            rows.take(visible).forEach { row ->
                val rowColor = when (row.kind) {
                    DiffKind.ADD -> DiffAdd.copy(alpha = 0.18f)
                    DiffKind.DEL -> DiffDel.copy(alpha = 0.18f)
                    DiffKind.PLAIN -> Color.Transparent
                }
                Row(
                    modifier = Modifier.fillMaxWidth().background(rowColor).padding(horizontal = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = row.oldLine,
                        color = mutedColor,
                        fontSize = 12.sp,
                        fontFamily = FontFamily.Monospace,
                        textAlign = TextAlign.End,
                        modifier = Modifier.width(26.dp),
                    )
                    Spacer(Modifier.width(6.dp))
                    Text(
                        text = row.newLine,
                        color = mutedColor,
                        fontSize = 12.sp,
                        fontFamily = FontFamily.Monospace,
                        textAlign = TextAlign.End,
                        modifier = Modifier.width(26.dp),
                    )
                    Spacer(Modifier.width(6.dp))
                    Text(
                        text = row.text,
                        color = fgColor,
                        fontSize = 12.sp,
                        lineHeight = 20.sp,
                        fontFamily = FontFamily.Monospace,
                        maxLines = 1,
                    )
                }
            }
        }
    }
}

private enum class DiffKind { PLAIN, ADD, DEL }

private data class DiffRow(val oldLine: String, val newLine: String, val text: String, val kind: DiffKind)
