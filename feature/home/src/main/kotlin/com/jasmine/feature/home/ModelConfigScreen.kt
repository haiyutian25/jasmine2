package com.jasmine.feature.home

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.composables.icons.lucide.R as LucideR
import com.jasmine.domain.model.ChatModelProfile
import java.util.Locale

internal val MaxInputOptions = listOf(
    128_000L, 200_000L, 272_000L, 300_000L, 400_000L, 600_000L, 1_000_000L, 2_000_000L,
)
private val MaxOutputOptions = listOf(8_000L, 16_000L, 32_000L, 64_000L, 128_000L, 256_000L, 384_000L)
private val EffortOptions = listOf("none", "low", "high", "max")
private val CapabilityOptions = listOf("工具调用", "图片输入", "推理")
private val ProtocolOptions = listOf("openai", "anthropic", "gemini")
private val ApiOptions = listOf("chat", "responses")

/** 原型 model-config.html 的配色（浅色/深色随当前实际主题切换）。 */
internal data class ModelConfigPalette(
    val background: Color,
    val card: Color,
    val ink: Color,
    val sub: Color,
    val line: Color,
    val brand: Color,
    val onBrand: Color,
    val tint: Color,
    val bad: Color,
)

@Composable
internal fun rememberModelConfigPalette(): ModelConfigPalette {
    val dark = MaterialTheme.colorScheme.background.luminance() < 0.5f
    return remember(dark) {
        if (dark) {
            ModelConfigPalette(
                background = Color(0xFF14141A),
                card = Color(0xFF1E1E27),
                ink = Color(0xFFECECF4),
                sub = Color(0xFFA2A2B4),
                line = Color(0xFF34343F),
                brand = Color(0xFFB7AFFF),
                onBrand = Color(0xFF1D1466),
                tint = Color(0xFF2D2A52),
                bad = Color(0xFFFFB4AB),
            )
        } else {
            ModelConfigPalette(
                background = Color(0xFFF5F5FA),
                card = Color.White,
                ink = Color(0xFF1B1B24),
                sub = Color(0xFF6A6A7A),
                line = Color(0xFFDEDEE8),
                brand = Color(0xFF3A2DB5),
                onBrand = Color.White,
                tint = Color(0xFFECEBFB),
                bad = Color(0xFFB3261E),
            )
        }
    }
}

/** 模型配置：服务商列表 + 添加/编辑表单（按原型 model-config.html）。 */
@Composable
internal fun ModelConfigPage(
    profiles: List<ChatModelProfile>,
    activeModel: String,
    onSave: (ChatModelProfile, String?) -> Unit,
    onDelete: (String) -> Unit,
) {
    // null = 列表页；"" = 新增；其他 = 编辑对应模型 ID
    var editingKey by rememberSaveable { mutableStateOf<String?>(null) }
    val listState = rememberLazyListState()
    if (editingKey == null) {
        ModelConfigListPage(
            profiles = profiles,
            activeModel = activeModel,
            listState = listState,
            onAdd = { editingKey = "" },
            onEdit = { editingKey = it },
        )
    } else {
        val editingProfile = profiles.firstOrNull { it.id == editingKey }
        ModelConfigFormPage(
            initial = editingProfile ?: defaultModelProfile(),
            isEditing = editingProfile != null,
            onBack = { editingKey = null },
            onSave = { profile ->
                onSave(profile, editingProfile?.id)
                editingKey = null
            },
            onDelete = { id ->
                onDelete(id)
                editingKey = null
            },
        )
    }
}

private fun defaultModelProfile(): ChatModelProfile = ChatModelProfile(
    id = "",
    providerName = "",
    baseUrl = "",
    apiKey = "",
    model = "",
    protocol = "openai",
    api = "chat",
    supportsToolCall = true,
    supportsImages = false,
    supportsReasoning = true,
    maxInputTokens = 128_000L,
    maxOutputTokens = 8_000L,
    effortLevels = EffortOptions,
    defaultEffort = "low",
)

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ModelConfigListPage(
    profiles: List<ChatModelProfile>,
    activeModel: String,
    listState: LazyListState,
    onAdd: () -> Unit,
    onEdit: (String) -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    SettingsMenuLayout(title = stringResource(R.string.settings_model_provider)) {
        if (profiles.isEmpty()) {
            Column(
                modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState())
                    .padding(start = 30.dp, end = 30.dp, bottom = 88.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                ModelServiceMark(Modifier.size(96.dp).background(colors.primaryContainer, CircleShape).padding(16.dp))
                Spacer(Modifier.height(22.dp))
                Text(
                    stringResource(R.string.settings_model_empty),
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.SemiBold,
                    color = colors.onSurface,
                    textAlign = TextAlign.Center,
                )
                Text(
                    stringResource(R.string.settings_model_empty_hint),
                    color = colors.onSurface.copy(alpha = 0.66f),
                    style = MaterialTheme.typography.bodyMedium,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.padding(top = 8.dp, bottom = 20.dp),
                )
                AddModelProviderButton(onAdd)
            }
        } else {
            FlowRow(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                itemVerticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = pluralStringResource(R.plurals.settings_model_count, profiles.size, profiles.size),
                    color = colors.onSurface.copy(alpha = 0.68f),
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.padding(start = 4.dp, end = 12.dp),
                )
                AddModelProviderButton(onAdd)
            }
            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                state = listState,
                contentPadding = SettingsListPadding,
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                items(profiles, key = { it.id }) { profile ->
                    val active = activeModel.isNotBlank() && (profile.id == activeModel || profile.model == activeModel)
                    ModelServiceRow(profile, active, onEdit = { onEdit(profile.id) })
                }
            }
        }
    }
}

@Composable
private fun AddModelProviderButton(onAdd: () -> Unit) {
    Button(
        onClick = onAdd,
        shape = RoundedCornerShape(14.dp),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp),
    ) {
        Icon(Icons.Filled.Add, contentDescription = null, modifier = Modifier.size(18.dp))
        Spacer(Modifier.width(6.dp))
        Text(stringResource(R.string.settings_model_add))
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ModelServiceRow(profile: ChatModelProfile, active: Boolean, onEdit: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val name = profile.model.ifBlank { profile.id }
    val provider = profile.providerName.trim()
    val protocol = profile.protocol.ifBlank { "openai" }
    val protocolName = protocolLabel(protocol)
    val label = provider.ifBlank { protocolName }
    Row(
        modifier = Modifier.fillMaxWidth().clip(SettingsCardShape).background(colors.surface)
            .border(
                width = if (active) 1.5.dp else 1.dp,
                color = if (active) colors.primary.copy(alpha = 0.65f) else colors.outlineVariant,
                shape = SettingsCardShape,
            )
            .clickable(role = Role.Button, onClickLabel = stringResource(R.string.settings_model_edit), onClick = onEdit)
            .padding(16.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(
            modifier = Modifier.size(42.dp).background(
                if (active) colors.primary else colors.primaryContainer,
                RoundedCornerShape(14.dp),
            ),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                label.take(label.offsetByCodePoints(0, 1)).uppercase(Locale.ROOT),
                modifier = Modifier.clearAndSetSemantics { },
                color = if (active) colors.onPrimary else colors.primary,
                fontSize = 19.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                textAlign = TextAlign.Center,
            )
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            ModelServiceTitle(name, active)
            if (provider.isNotEmpty() && provider != name) {
                Text(
                    text = provider,
                    color = colors.onSurface.copy(alpha = 0.68f),
                    style = MaterialTheme.typography.bodyMedium,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            FlowRow(
                modifier = Modifier.fillMaxWidth().padding(top = 5.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                val responses = protocol == "openai" && profile.api == "responses"
                ServiceLabel(if (responses) "$protocolName ${apiLabel(profile.api)}" else protocolName)
                profile.maxInputTokens?.takeIf { it > 0 }?.let {
                    ServiceLabel(stringResource(R.string.settings_model_input_limit, tokenLabel(it)))
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ModelServiceTitle(name: String, active: Boolean) {
    val colors = MaterialTheme.colorScheme
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        FlowRow(
            modifier = Modifier.weight(1f),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
            itemVerticalAlignment = Alignment.CenterVertically,
        ) {
            // 版本、日期等常在模型名末尾，换行保留完整名称。
            Text(
                text = name,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
                color = colors.onSurface,
            )
            if (active) ServiceLabel(stringResource(R.string.settings_model_active), highlighted = true)
        }
        Icon(
            painterResource(LucideR.drawable.lucide_ic_square_pen),
            contentDescription = null,
            tint = if (active) colors.primary else colors.onSurfaceVariant,
            modifier = Modifier.padding(top = 3.dp).size(19.dp),
        )
    }
}

@Composable
private fun ServiceLabel(text: String, highlighted: Boolean = false) {
    val colors = MaterialTheme.colorScheme
    Text(
        text = text,
        color = if (highlighted) colors.primary else colors.onSurface.copy(alpha = 0.7f),
        style = MaterialTheme.typography.labelMedium,
        modifier = Modifier
            .background(
                color = if (highlighted) colors.primaryContainer else colors.surfaceVariant,
                shape = if (highlighted) CircleShape else RoundedCornerShape(7.dp),
            )
            .padding(horizontal = 8.dp, vertical = if (highlighted) 2.dp else 4.dp),
    )
}

@Composable
private fun ModelConfigFormPage(
    initial: ChatModelProfile,
    isEditing: Boolean,
    onBack: () -> Unit,
    onSave: (ChatModelProfile) -> Unit,
    onDelete: (String) -> Unit,
) {
    val palette = rememberModelConfigPalette()
    var draft by remember { mutableStateOf(initial) }
    var showKey by remember { mutableStateOf(false) }
    var armedDelete by remember { mutableStateOf(false) }
    var levelsExpanded by remember { mutableStateOf(false) }
    var manualInput by remember { mutableStateOf(initial.maxInputTokens?.toString().orEmpty()) }
    var manualInputError by remember { mutableStateOf(false) }

    val urlValid = Regex("^https?://\\S+$").matches(draft.baseUrl.trim())
    val requiredFilled = draft.providerName.isNotBlank() &&
        draft.baseUrl.isNotBlank() &&
        draft.apiKey.isNotBlank() &&
        draft.model.isNotBlank()
    val levelsValid = !draft.supportsReasoning || draft.effortLevels.isNotEmpty()
    val valid = requiredFilled && urlValid && levelsValid
    val message = if (valid) "" else "请填完整，地址以 http(s):// 开头；推理模型至少选一个档位"

    BackHandler(onBack = onBack)

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(palette.background)
            .imePadding(),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 12.dp, end = 76.dp, top = 8.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "←",
                color = palette.ink,
                fontSize = 24.sp,
                modifier = Modifier
                    .clip(RoundedCornerShape(10.dp))
                    .clickable(onClick = onBack)
                    .padding(horizontal = 8.dp, vertical = 4.dp),
            )
            Spacer(Modifier.width(6.dp))
            Text(
                text = if (isEditing) "编辑服务商" else "添加服务商",
                color = palette.ink,
                fontSize = 20.sp,
                fontWeight = FontWeight.Bold,
            )
        }

        Column(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(start = 16.dp, end = 16.dp),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(16.dp))
                    .background(palette.card)
                    .padding(horizontal = 14.dp),
            ) {
                FormField(label = "名称", palette = palette) {
                    FormInput(
                        value = draft.providerName,
                        onValueChange = { draft = draft.copy(providerName = it) },
                        placeholder = "给它起个名字",
                        palette = palette,
                    )
                }
                FormDivider(palette)
                FormField(label = "Base URL", palette = palette) {
                    FormInput(
                        value = draft.baseUrl,
                        onValueChange = { draft = draft.copy(baseUrl = it) },
                        placeholder = "https://",
                        palette = palette,
                    )
                }
                FormDivider(palette)
                FormField(label = "API Key", palette = palette) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.weight(1f)) {
                            FormInput(
                                value = draft.apiKey,
                                onValueChange = { draft = draft.copy(apiKey = it) },
                                placeholder = "",
                                palette = palette,
                                visualTransformation = if (showKey) {
                                    VisualTransformation.None
                                } else {
                                    PasswordVisualTransformation()
                                },
                            )
                        }
                        Text(
                            text = if (showKey) "隐藏" else "显示",
                            color = palette.brand,
                            fontSize = 13.sp,
                            modifier = Modifier
                                .clip(RoundedCornerShape(8.dp))
                                .clickable { showKey = !showKey }
                                .padding(horizontal = 8.dp, vertical = 8.dp),
                        )
                    }
                }
                FormDivider(palette)
                FormField(label = "模型名", palette = palette) {
                    FormInput(
                        value = draft.model,
                        onValueChange = { draft = draft.copy(model = it) },
                        placeholder = "",
                        palette = palette,
                    )
                }
                FormDivider(palette)
                FormField(label = "接口协议", palette = palette) {
                    SelectField(
                        value = draft.protocol,
                        options = ProtocolOptions,
                        labelOf = { protocolLabel(it) },
                        palette = palette,
                        onSelect = { draft = draft.copy(protocol = it) },
                    )
                }
                if (draft.protocol == "openai") {
                    FormDivider(palette)
                    FormField(label = "传输协议", palette = palette) {
                        SelectField(
                            value = draft.api,
                            options = ApiOptions,
                            labelOf = { apiLabel(it) },
                            palette = palette,
                            onSelect = { draft = draft.copy(api = it) },
                        )
                    }
                }
            }

            Text(
                text = "模型能力",
                color = palette.sub,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.padding(start = 4.dp, top = 18.dp, bottom = 8.dp),
            )
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(16.dp))
                    .background(palette.card)
                    .padding(horizontal = 14.dp),
            ) {
                Column(Modifier.padding(vertical = 10.dp)) {
                    Text("支持的能力", color = palette.sub, fontSize = 12.sp)
                    Spacer(Modifier.height(6.dp))
                    CapabilityChecks(
                        draft = draft,
                        palette = palette,
                        onChange = { draft = it },
                    )
                }
                FormDivider(palette)
                FormField(label = "最大输入", palette = palette) {
                    val inputOptions = withCurrentOption(MaxInputOptions, draft.maxInputTokens)
                    SelectField(
                        value = draft.maxInputTokens?.let(::tokenLabel).orEmpty(),
                        options = inputOptions.map(::tokenLabel),
                        labelOf = { it },
                        palette = palette,
                        onSelect = { label ->
                            val tokens = parseTokenLabel(label)
                            draft = draft.copy(maxInputTokens = tokens)
                            if (tokens != null) {
                                manualInput = tokens.toString()
                                manualInputError = false
                            }
                        },
                    )
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Box(Modifier.weight(1f)) {
                            FormInput(
                                value = manualInput,
                                onValueChange = { value ->
                                    manualInput = value.filter { ch ->
                                        ch.isDigit() || ch == '.' || ch == 'K' || ch == 'k' ||
                                            ch == 'M' || ch == 'm'
                                    }
                                    manualInputError = false
                                },
                                placeholder = "手动输入，如 4096 或 128K",
                                palette = palette,
                            )
                        }
                        Spacer(Modifier.width(8.dp))
                        Text(
                            text = "应用",
                            color = if (manualInput.isNotBlank()) palette.brand else palette.sub,
                            fontSize = 14.sp,
                            modifier = Modifier
                                .clip(RoundedCornerShape(8.dp))
                                .clickable {
                                    val parsed = parseTokenLabel(manualInput)
                                    if (parsed != null) {
                                        draft = draft.copy(maxInputTokens = parsed)
                                        manualInput = parsed.toString()
                                        manualInputError = false
                                    } else {
                                        manualInputError = true
                                    }
                                }
                                .padding(horizontal = 10.dp, vertical = 8.dp),
                        )
                    }
                    if (manualInputError) {
                        Text(
                            text = "请输入大于 0 的 token 数，例如 4096、128K 或 1M",
                            color = palette.bad,
                            fontSize = 12.sp,
                        )
                    }
                }
                FormDivider(palette)
                FormField(label = "最大输出", palette = palette) {
                    val outputOptions = withCurrentOption(MaxOutputOptions, draft.maxOutputTokens)
                    SelectField(
                        value = draft.maxOutputTokens?.let(::tokenLabel).orEmpty(),
                        options = outputOptions.map(::tokenLabel),
                        labelOf = { it },
                        palette = palette,
                        onSelect = { label -> draft = draft.copy(maxOutputTokens = parseTokenLabel(label)) },
                    )
                }
                if (draft.supportsReasoning) {
                    FormDivider(palette)
                    Column(Modifier.padding(vertical = 10.dp)) {
                        Text("思考强度档位", color = palette.sub, fontSize = 12.sp)
                        Box {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .clickable { levelsExpanded = true }
                                    .padding(vertical = 10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(
                                    text = draft.effortLevels.joinToString("、").ifBlank { "请选择" },
                                    color = palette.ink,
                                    fontSize = 16.sp,
                                    modifier = Modifier.weight(1f),
                                )
                                Icon(
                                    imageVector = Icons.Filled.KeyboardArrowDown,
                                    contentDescription = null,
                                    tint = palette.sub,
                                    modifier = Modifier.size(18.dp),
                                )
                            }
                            DropdownMenu(
                                expanded = levelsExpanded,
                                onDismissRequest = { levelsExpanded = false },
                                modifier = Modifier.background(palette.card),
                            ) {
                                EffortOptions.forEach { level ->
                                    val checked = level in draft.effortLevels
                                    DropdownMenuItem(
                                        text = {
                                            Row(
                                                verticalAlignment = Alignment.CenterVertically,
                                                horizontalArrangement = Arrangement.spacedBy(10.dp),
                                            ) {
                                                ProtoCheckbox(checked = checked, palette = palette)
                                                Text(
                                                    text = level,
                                                    color = palette.ink,
                                                    fontSize = 15.sp,
                                                )
                                            }
                                        },
                                        onClick = {
                                            val next = EffortOptions.filter {
                                                if (it == level) !checked else it in draft.effortLevels
                                            }
                                            val nextDefault = if (draft.defaultEffort in next) {
                                                draft.defaultEffort
                                            } else {
                                                next.firstOrNull().orEmpty()
                                            }
                                            draft = draft.copy(
                                                effortLevels = next,
                                                defaultEffort = nextDefault,
                                            )
                                        },
                                    )
                                }
                            }
                        }
                    }
                    if (draft.supportsReasoning) {
                        FormDivider(palette)
                        FormField(label = "默认思考强度", palette = palette) {
                            SelectField(
                                value = draft.defaultEffort,
                                options = draft.effortLevels,
                                labelOf = { it },
                                palette = palette,
                                onSelect = { draft = draft.copy(defaultEffort = it) },
                            )
                        }
                    }
                }
            }

            if (isEditing) {
                Text(
                    text = if (armedDelete) "再点一次确认删除" else "删除服务商",
                    color = palette.bad,
                    fontSize = 15.sp,
                    textAlign = TextAlign.Center,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(top = 8.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .clickable {
                            if (armedDelete) onDelete(initial.id) else armedDelete = true
                        }
                        .padding(vertical = 12.dp),
                )
            }
            Spacer(Modifier.height(12.dp))
        }

        Column(
            modifier = Modifier
                .fillMaxWidth()
                .background(palette.background)
                .navigationBarsPadding()
                .padding(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 12.dp),
        ) {
            Text(
                text = message,
                color = palette.bad,
                fontSize = 13.sp,
                textAlign = TextAlign.Center,
                modifier = Modifier.fillMaxWidth().heightIn(min = 20.dp),
            )
            Spacer(Modifier.height(6.dp))
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(48.dp)
                    .clip(RoundedCornerShape(24.dp))
                    .background(if (valid) palette.brand else palette.brand.copy(alpha = 0.4f))
                    .clickable(enabled = valid) {
                        val normalized = draft.copy(
                            providerName = draft.providerName.trim(),
                            baseUrl = draft.baseUrl.trim(),
                            apiKey = draft.apiKey.trim(),
                            model = draft.model.trim(),
                            id = draft.model.trim(),
                            defaultEffort = if (draft.supportsReasoning) {
                                draft.defaultEffort.takeIf { it in draft.effortLevels }
                                    ?: draft.effortLevels.firstOrNull().orEmpty()
                            } else {
                                ""
                            },
                        )
                        onSave(normalized)
                    },
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = "保存",
                    color = palette.onBrand,
                    fontSize = 16.sp,
                    fontWeight = FontWeight.Bold,
                )
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun CapabilityChecks(
    draft: ChatModelProfile,
    palette: ModelConfigPalette,
    onChange: (ChatModelProfile) -> Unit,
) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        CapabilityOptions.forEach { option ->
            val checked = when (option) {
                "工具调用" -> draft.supportsToolCall
                "图片输入" -> draft.supportsImages
                else -> draft.supportsReasoning
            }
            Row(
                modifier = Modifier
                    .clip(RoundedCornerShape(8.dp))
                    .clickable {
                        onChange(
                            when (option) {
                                "工具调用" -> draft.copy(supportsToolCall = !checked)
                                "图片输入" -> draft.copy(supportsImages = !checked)
                                else -> draft.copy(supportsReasoning = !checked)
                            },
                        )
                    }
                    .padding(vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                ProtoCheckbox(checked = checked, palette = palette)
                Text(
                    text = option,
                    color = if (checked) palette.ink else palette.sub,
                    fontSize = 14.sp,
                )
            }
        }
    }
}

@Composable
private fun ProtoCheckbox(checked: Boolean, palette: ModelConfigPalette) {
    Box(
        modifier = Modifier
            .size(20.dp)
            .clip(RoundedCornerShape(6.dp))
            .background(if (checked) palette.brand else Color.Transparent)
            .border(2.dp, if (checked) palette.brand else palette.sub, RoundedCornerShape(6.dp)),
        contentAlignment = Alignment.Center,
    ) {
        if (checked) {
            Text(
                text = "✓",
                color = palette.onBrand,
                fontSize = 12.sp,
                fontWeight = FontWeight.Bold,
            )
        }
    }
}

@Composable
private fun FormField(
    label: String,
    palette: ModelConfigPalette,
    content: @Composable () -> Unit,
) {
    Column(Modifier.padding(vertical = 10.dp)) {
        Text(label, color = palette.sub, fontSize = 12.sp)
        Spacer(Modifier.height(2.dp))
        content()
    }
}

@Composable
private fun FormDivider(palette: ModelConfigPalette) {
    Box(
        Modifier
            .fillMaxWidth()
            .height(1.dp)
            .background(palette.line),
    )
}

@Composable
private fun FormInput(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    palette: ModelConfigPalette,
    visualTransformation: VisualTransformation = VisualTransformation.None,
) {
    BasicTextField(
        value = value,
        onValueChange = onValueChange,
        singleLine = true,
        textStyle = TextStyle(color = palette.ink, fontSize = 16.sp),
        cursorBrush = SolidColor(palette.brand),
        visualTransformation = visualTransformation,
        modifier = Modifier.fillMaxWidth().heightIn(min = 32.dp),
        decorationBox = { inner ->
            Box(contentAlignment = Alignment.CenterStart) {
                if (value.isEmpty() && placeholder.isNotEmpty()) {
                    Text(placeholder, color = palette.sub, fontSize = 16.sp)
                }
                inner()
            }
        },
    )
}

@Composable
private fun SelectField(
    value: String,
    options: List<String>,
    labelOf: (String) -> String,
    palette: ModelConfigPalette,
    onSelect: (String) -> Unit,
) {
    var expanded by remember { mutableStateOf(false) }
    Box {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(10.dp))
                .clickable { expanded = true }
                .padding(vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = labelOf(value),
                color = palette.ink,
                fontSize = 16.sp,
                modifier = Modifier.weight(1f),
            )
            Icon(
                imageVector = Icons.Filled.KeyboardArrowDown,
                contentDescription = null,
                tint = palette.sub,
                modifier = Modifier.size(18.dp),
            )
        }
        DropdownMenu(
            expanded = expanded,
            onDismissRequest = { expanded = false },
            modifier = Modifier.background(palette.card),
        ) {
            options.forEach { option ->
                val selected = option == value
                DropdownMenuItem(
                    text = {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                text = labelOf(option),
                                color = if (selected) palette.brand else palette.ink,
                                fontSize = 15.sp,
                                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                                modifier = Modifier.weight(1f),
                            )
                            if (selected) {
                                Text(text = "✓", color = palette.brand, fontSize = 16.sp)
                            }
                        }
                    },
                    onClick = {
                        onSelect(option)
                        expanded = false
                    },
                )
            }
        }
    }
}

private fun protocolLabel(value: String): String = when (value) {
    "openai" -> "OpenAI"
    "anthropic" -> "Anthropic"
    "gemini" -> "Gemini"
    else -> value
}

private fun apiLabel(value: String): String = when (value) {
    "chat" -> "Chat Completions"
    "responses" -> "Responses"
    else -> value
}

internal fun withCurrentOption(options: List<Long>, current: Long?): List<Long> {
    if (current == null || current <= 0 || current in options) return options
    return (options + current).distinct().sorted()
}

internal fun tokenLabel(tokens: Long): String = when {
    tokens >= 1_000_000L && tokens % 1_000_000L == 0L -> "${tokens / 1_000_000L}M"
    tokens >= 1_000L && tokens % 1_000L == 0L -> "${tokens / 1_000L}K"
    tokens >= 1_000_000L -> String.format(Locale.US, "%.2f", tokens / 1_000_000.0)
        .trimEnd('0').trimEnd('.') + "M"
    else -> tokens.toString()
}

internal fun parseTokenLabel(label: String): Long? {
    val text = label.trim().uppercase().replace(" ", "")
    if (text.isEmpty()) return null
    val multiplier = when {
        text.endsWith("M") -> 1_000_000.0
        text.endsWith("K") -> 1_000.0
        else -> 1.0
    }
    val number = if (multiplier == 1.0) text else text.dropLast(1)
    val value = number.toDoubleOrNull() ?: return null
    if (!value.isFinite()) return null
    val scaled = value * multiplier
    if (scaled <= 0.0 || scaled >= Long.MAX_VALUE.toDouble()) return null
    return scaled.toLong().takeIf { it > 0 }
}
