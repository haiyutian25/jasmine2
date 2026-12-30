package com.jasmine.feature.home

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.jasmine.domain.model.ChatModelProfile
import com.jasmine.domain.model.ChatProviderConfig
import com.jasmine.domain.model.ChatReasoningEffortTable

/**
 * 聊天页模型选择弹窗（对应原型「模型 / 思考强度」二级页）：
 * - 第一页：模型列表 + 「思考强度」入口；
 * - 第二页：按当前模型档位表列出可选档位。
 */
@Composable
internal fun ModelPickerSheetContent(
    profiles: List<ChatModelProfile>,
    config: ChatProviderConfig,
    effortTable: ChatReasoningEffortTable,
    boxColor: Color,
    background: Color,
    fgColor: Color,
    mutedColor: Color,
    onSelectModel: (ChatModelProfile) -> Unit,
    onSelectEffort: (String) -> Unit,
    onUpdateContextLength: (ChatModelProfile, Long) -> Unit = { _, _ -> },
) {
    var page by remember { mutableStateOf(0) }
    var contextMenuKey by remember { mutableStateOf<String?>(null) }
    val models = remember(profiles, config) {
        buildList {
            addAll(profiles)
            if (config.model.isNotBlank() && profiles.none { it.model == config.model || it.id == config.model }) {
                add(
                    ChatModelProfile(
                        id = config.model,
                        providerName = "",
                        baseUrl = config.baseUrl,
                        apiKey = config.apiKey,
                        model = config.model,
                        protocol = config.protocol,
                        api = config.api,
                        defaultEffort = config.reasoningEffort,
                        supportsReasoning = effortTable.options.isNotEmpty(),
                        effortLevels = effortTable.options.map { it.value },
                    ),
                )
            }
        }
    }
    val selectedEffort = config.reasoningEffort.trim().ifBlank { effortTable.defaultValue }
    val accent = MaterialTheme.colorScheme.primary

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(start = 16.dp, end = 16.dp, bottom = 24.dp),
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 40.dp)
                .padding(bottom = 8.dp),
            contentAlignment = Alignment.Center,
        ) {
            if (page != 0) {
                Text(
                    text = "←",
                    color = fgColor,
                    fontSize = 22.sp,
                    modifier = Modifier
                        .align(Alignment.CenterStart)
                        .clip(RoundedCornerShape(10.dp))
                        .clickable { page = 0 }
                        .padding(horizontal = 6.dp, vertical = 2.dp),
                )
            }
            Text(
                text = if (page == 0) "模型" else "思考强度",
                color = fgColor,
                fontSize = 17.sp,
                fontWeight = FontWeight.Bold,
                textAlign = TextAlign.Center,
                modifier = Modifier.fillMaxWidth(),
            )
        }

        if (page == 0) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(22.dp))
                    .background(boxColor),
                verticalArrangement = Arrangement.spacedBy(3.dp),
            ) {
                if (models.isEmpty()) {
                    Text(
                        text = stringResource(R.string.settings_model_setup_hint),
                        color = mutedColor,
                        fontSize = 14.sp,
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(background)
                            .padding(horizontal = 16.dp, vertical = 18.dp),
                    )
                } else {
                    models.forEachIndexed { index, profile ->
                        val rowKey = profile.id.ifBlank { profile.model }.ifBlank { index.toString() }
                        val selected = profile.model == config.model || profile.id == config.model
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .heightIn(min = 60.dp)
                                .background(background)
                                .clickable { onSelectModel(profile) }
                                .padding(horizontal = 16.dp, vertical = 12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Text(
                                text = profile.model.ifBlank { profile.id },
                                color = if (selected) accent else fgColor,
                                fontSize = 16.sp,
                                fontWeight = if (selected) FontWeight.Medium else FontWeight.Normal,
                                modifier = Modifier.weight(1f),
                            )
                            // 模型名后的上下文长度标签：单独点击可原地修改最大输入长度
                            Box {
                                Text(
                                    text = profile.maxInputTokens?.let(::tokenLabel) ?: "未设置",
                                    color = mutedColor,
                                    fontSize = 13.sp,
                                    modifier = Modifier
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(boxColor)
                                        .clickable { contextMenuKey = rowKey }
                                        .padding(horizontal = 8.dp, vertical = 5.dp),
                                )
                                DropdownMenu(
                                    expanded = contextMenuKey == rowKey,
                                    onDismissRequest = { contextMenuKey = null },
                                ) {
                                    withCurrentOption(MaxInputOptions, profile.maxInputTokens)
                                        .forEach { tokens ->
                                            DropdownMenuItem(
                                                text = {
                                                    Text(
                                                        text = tokenLabel(tokens),
                                                        fontSize = 15.sp,
                                                        fontWeight = if (tokens == profile.maxInputTokens) {
                                                            FontWeight.Medium
                                                        } else {
                                                            FontWeight.Normal
                                                        },
                                                    )
                                                },
                                                onClick = {
                                                    contextMenuKey = null
                                                    if (tokens != profile.maxInputTokens) {
                                                        onUpdateContextLength(profile, tokens)
                                                    }
                                                },
                                            )
                                        }
                                }
                            }
                            if (selected) {
                                Text(text = "✓", color = accent, fontSize = 20.sp)
                            }
                        }
                    }
                }
            }
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 12.dp)
                    .clip(RoundedCornerShape(22.dp))
                    .background(boxColor),
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 60.dp)
                        .background(background)
                        .clickable { page = 1 }
                        .padding(horizontal = 16.dp, vertical = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "思考强度",
                        color = fgColor,
                        fontSize = 16.sp,
                        fontWeight = FontWeight.Medium,
                        modifier = Modifier.weight(1f),
                    )
                    Text(
                        text = effortLabel(effortTable, selectedEffort).ifBlank { "默认" },
                        color = mutedColor,
                        fontSize = 15.sp,
                    )
                    Text(
                        text = " ›",
                        color = mutedColor,
                        fontSize = 16.sp,
                    )
                }
            }
        } else {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(22.dp))
                    .background(boxColor),
                verticalArrangement = Arrangement.spacedBy(3.dp),
            ) {
                if (effortTable.options.isEmpty()) {
                    Text(
                        text = "当前模型没有可选思考强度",
                        color = mutedColor,
                        fontSize = 14.sp,
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(background)
                            .padding(horizontal = 16.dp, vertical = 18.dp),
                    )
                } else {
                    effortTable.options.forEach { option ->
                        val selected = option.value == selectedEffort
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .heightIn(min = 60.dp)
                                .background(background)
                                .clickable { onSelectEffort(option.value) }
                                .padding(horizontal = 16.dp, vertical = 12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = option.label,
                                color = if (selected) accent else fgColor,
                                fontSize = 16.sp,
                                fontWeight = if (selected) FontWeight.Medium else FontWeight.Normal,
                                modifier = Modifier.weight(1f),
                            )
                            if (selected) {
                                Text(text = "✓", color = accent, fontSize = 20.sp)
                            }
                        }
                    }
                }
            }
        }
    }
}

private fun effortLabel(table: ChatReasoningEffortTable, value: String): String =
    table.options.firstOrNull { it.value == value }?.label ?: value
