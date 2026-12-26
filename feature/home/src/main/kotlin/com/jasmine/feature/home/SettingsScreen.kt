package com.jasmine.feature.home

import android.content.Intent
import androidx.activity.compose.BackHandler
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.core.net.toUri
import com.composables.icons.lucide.R as LucideR
import com.jasmine.core.designsystem.LocalThemeReveal
import com.jasmine.core.designsystem.floating.FloatingActionItem
import com.jasmine.core.designsystem.floating.FloatingTopBar
import com.jasmine.core.ui.asString
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import com.jasmine.domain.model.AppLanguage
import com.jasmine.domain.model.AppUpdateInfo
import com.jasmine.domain.model.ChatProviderConfig
import com.jasmine.domain.model.ChatReasoningEffortTable
import com.jasmine.domain.model.AppTheme
import com.jasmine.domain.model.NavigationStyle
import kotlin.math.roundToInt

/** 菜单卡片的细描边宽度。 */
private val CardBorderWidth = 1.dp

/** 设置页内部的子页面。 */
internal enum class SettingsPage {
    MENU,
    LANGUAGE,
    NAVIGATION_STYLE,
    PREVIEW,
    MODEL_PROVIDER,
    UPDATE,
    ABOUT,
}

/**
 * 设置：一个菜单页 + 每个功能一个子页面。
 *
 * 页面盖在棋盘页之上而不是替换它，所以返回时棋局还在。
 * 系统返回键先在子页面之间回退，再关闭设置。
 */
@Composable
internal fun SettingsRoute(
    state: HomeUiState,
    onBack: () -> Unit,
    onSelectNavigationStyle: (NavigationStyle) -> Unit,
    onSelectAppTheme: (AppTheme) -> Unit,
    onSelectAppLanguage: (AppLanguage) -> Unit,
    onCheckForUpdate: () -> Unit,
    onDownloadUpdate: () -> Unit,
    onCancelUpdateDownload: () -> Unit,
    onInstallUpdate: (String) -> Unit,
    onSaveConfig: (ChatProviderConfig) -> Unit,
    onLoadReasoningEffortTable: (String, String, String) -> ChatReasoningEffortTable,
) {
    var page by rememberSaveable { mutableStateOf(SettingsPage.MENU) }
    // 子页面回菜单，菜单退出设置；系统返回键与悬浮按钮走同一条路径。
    val onUp: () -> Unit = { if (page == SettingsPage.MENU) onBack() else page = SettingsPage.MENU }

    BackHandler(onBack = onUp)

    Surface(
        modifier = Modifier.fillMaxSize(),
        // 页面底色与主题一致，卡片才像浮在页面上
        color = MaterialTheme.colorScheme.background,
    ) {
        Box(Modifier.fillMaxSize()) {
            Column(Modifier.fillMaxSize().statusBarsPadding()) {
                when (page) {
                    SettingsPage.MENU -> SettingsMenuPage(
                        state = state,
                        onSelectAppTheme = onSelectAppTheme,
                        onOpenLanguage = { page = SettingsPage.LANGUAGE },
                        onOpenNavigation = { page = SettingsPage.NAVIGATION_STYLE },
                        onOpenPreview = { page = SettingsPage.PREVIEW },
                        onOpenModelProvider = { page = SettingsPage.MODEL_PROVIDER },
                        onOpenUpdate = { page = SettingsPage.UPDATE },
                        onOpenAbout = { page = SettingsPage.ABOUT },
                    )

                    SettingsPage.LANGUAGE -> LanguagePage(
                        language = state.appLanguage,
                        onSelect = onSelectAppLanguage,
                    )

                    SettingsPage.NAVIGATION_STYLE -> NavigationStylePage(
                        style = state.navigationStyle,
                        onSelect = onSelectNavigationStyle,
                    )

                    SettingsPage.PREVIEW -> SimulatedPreviewPage()

                    SettingsPage.MODEL_PROVIDER -> ModelProviderPage(
                        config = state.config,
                        onLoadReasoningEffortTable = onLoadReasoningEffortTable,
                        onSave = { config ->
                            onSaveConfig(config)
                            page = SettingsPage.MENU
                        },
                    )

                    SettingsPage.UPDATE -> UpdatePage(
                        check = state.updateCheck,
                        install = state.updateInstall,
                        currentVersion = state.currentVersion,
                        onCheck = onCheckForUpdate,
                        onDownload = onDownloadUpdate,
                        onCancelDownload = onCancelUpdateDownload,
                        onInstall = onInstallUpdate,
                        onLater = { page = SettingsPage.MENU },
                    )

                    SettingsPage.ABOUT -> AboutPage(
                        currentVersion = state.currentVersion,
                        check = state.updateCheck,
                        onOpenUpdate = { page = SettingsPage.UPDATE },
                    )
                }
            }

            // 与主界面右上角设置按钮同款的独立浮层：只上报点击，返回哪一页由本页决定。
            FloatingTopBar(
                items = listOf(
                    FloatingActionItem(
                        id = "settings-back",
                        contentDescription = stringResource(R.string.settings_back),
                        icon = Icons.AutoMirrored.Filled.ArrowBack,
                        onClick = onUp,
                    ),
                ),
                modifier = Modifier.align(Alignment.TopEnd),
                style = surfaceFloatingStyle(),
            )
        }
    }
}

/**
 * 菜单页：按原型分两组——外观与语言、其他。
 *
 * 颜色模式仍然用原来那张三张预览的卡片（用户明确要求不跟着原型改成分段控件），
 * 其余每一行都是图标 + 标题 + 右侧说明 + 箭头。
 */
@Composable
private fun SettingsMenuPage(
    state: HomeUiState,
    onSelectAppTheme: (AppTheme) -> Unit,
    onOpenLanguage: () -> Unit,
    onOpenNavigation: () -> Unit,
    onOpenPreview: () -> Unit,
    onOpenModelProvider: () -> Unit,
    onOpenUpdate: () -> Unit,
    onOpenAbout: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState()),
    ) {
        // 原型把「设置」做成 30sp 的大标题，右侧留出悬浮返回按钮的位置
        Text(
            text = stringResource(R.string.settings_title),
            style = MaterialTheme.typography.headlineMedium.copy(fontSize = 30.sp),
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 20.dp, end = 76.dp, top = 12.dp, bottom = 2.dp),
        )

        Column(Modifier.padding(start = 16.dp, end = 16.dp, bottom = 24.dp)) {
            SettingsSectionLabel(text = stringResource(R.string.settings_section_appearance))
            ThemeModeCard(theme = state.appTheme, onSelect = onSelectAppTheme)
            Spacer(Modifier.height(12.dp))
            SettingsGroup {
                SettingsMenuRow(
                    icon = LucideR.drawable.lucide_ic_globe,
                    title = stringResource(R.string.settings_language),
                    trailing = stringResource(state.appLanguage.titleRes()),
                    onClick = onOpenLanguage,
                )
                SettingsGroupDivider()
                SettingsMenuRow(
                    icon = LucideR.drawable.lucide_ic_panel_bottom,
                    title = stringResource(R.string.settings_navigation_style),
                    trailing = stringResource(state.navigationStyle.titleRes()),
                    onClick = onOpenNavigation,
                )
            }

            SettingsSectionLabel(text = stringResource(R.string.settings_section_other))
            SettingsGroup {
                SettingsMenuRow(
                    icon = LucideR.drawable.lucide_ic_panel_bottom,
                    title = stringResource(R.string.settings_preview),
                    onClick = onOpenPreview,
                )
                SettingsGroupDivider()
                SettingsMenuRow(
                    icon = LucideR.drawable.lucide_ic_globe,
                    title = stringResource(R.string.settings_model_provider),
                    trailing = if (state.config.model.isBlank()) {
                        stringResource(R.string.settings_model_not_configured)
                    } else {
                        state.config.protocol
                    },
                    onClick = onOpenModelProvider,
                )
                SettingsGroupDivider()
                SettingsMenuRow(
                    icon = LucideR.drawable.lucide_ic_refresh_cw,
                    title = stringResource(R.string.settings_update),
                    trailing = state.currentVersion.ifBlank { "—" },
                    onClick = onOpenUpdate,
                )
                SettingsGroupDivider()
                SettingsMenuRow(
                    icon = LucideR.drawable.lucide_ic_info,
                    title = stringResource(R.string.settings_about),
                    onClick = onOpenAbout,
                )
            }
        }
    }
}

/** 分组小标题：比正文小、比说明淡，用来把卡片切成三块。 */
@Composable
private fun SettingsSectionLabel(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(start = 12.dp, top = 22.dp, bottom = 8.dp),
    )
}

/** 一组行合在一张卡片里，圆角与描边沿用原有的卡片样式。 */
@Composable
private fun SettingsGroup(content: @Composable ColumnScope.() -> Unit) {
    Surface(
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        border = BorderStroke(CardBorderWidth, MaterialTheme.colorScheme.outlineVariant),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(content = content)
    }
}

/** 行首的图标块：36dp 圆角底 + 20dp 线条图标，Lucide 的矢量自带黑色描边，用 tint 换成主题色。 */
@Composable
private fun SettingsIconTile(
    @DrawableRes icon: Int,
    modifier: Modifier = Modifier,
) {
    Box(
        modifier = modifier
            .size(36.dp)
            .background(
                MaterialTheme.colorScheme.primaryContainer,
                RoundedCornerShape(11.dp),
            ),
        contentAlignment = Alignment.Center,
    ) {
        Image(
            painter = painterResource(icon),
            contentDescription = null,
            colorFilter = ColorFilter.tint(MaterialTheme.colorScheme.primary),
            modifier = Modifier.size(20.dp),
        )
    }
}

@Composable
private fun SettingsGroupDivider() {
    HorizontalDivider(
        thickness = CardBorderWidth,
        color = MaterialTheme.colorScheme.outlineVariant,
    )
}

/** 三张预览的展示顺序：默认的「跟随系统」在左，然后深色，最后浅色。 */
private val ThemeOptions = listOf(AppTheme.SYSTEM, AppTheme.DARK, AppTheme.LIGHT)

/**
 * 颜色模式卡片：一张大卡片，里面并排三张缩小的界面预览，
 * 选中的那张套一圈主题色的描边，标题也跟着变色。
 */
@Composable
private fun ThemeModeCard(
    theme: AppTheme,
    onSelect: (AppTheme) -> Unit,
) {
    val systemDark = isSystemInDarkTheme()
    // 当前屏幕上实际是明是暗：目标明暗和它一样就没有扩散的必要
    val currentDark = theme.isDark(systemDark)
    Surface(
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        border = BorderStroke(CardBorderWidth, MaterialTheme.colorScheme.outlineVariant),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(Modifier.padding(horizontal = 16.dp, vertical = 18.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                SettingsIconTile(icon = LucideR.drawable.lucide_ic_sun_moon)
                Text(
                    text = stringResource(R.string.settings_color_mode),
                    style = MaterialTheme.typography.titleMedium,
                    modifier = Modifier.padding(start = 14.dp),
                )
            }
            Row(
                modifier = Modifier.fillMaxWidth().padding(top = 18.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                ThemeOptions.forEach { option ->
                    val optionDark = option.isDark(systemDark)
                    ThemeOptionTile(
                        theme = option,
                        selected = option == theme,
                        switchToDark = optionDark,
                        sameLook = optionDark == currentDark,
                        onClick = { onSelect(option) },
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }
    }
}

/** 单张预览 + 下方文字；整块（含文字）都是点击区，和图片里的交互一致。 */
@Composable
private fun ThemeOptionTile(
    theme: AppTheme,
    selected: Boolean,
    /** 目标是不是深色：决定扩散是往外长还是往里收。 */
    switchToDark: Boolean,
    /** 目标明暗和现在一样（例如浅色 ↔ 跟随系统且系统也是浅色）：直接换，不播扩散。 */
    sameLook: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val reveal = LocalThemeReveal.current
    // 圆形扩散的圆心：这张预览在屏幕上的中心
    var centerInWindow by remember { mutableStateOf(Offset.Zero) }
    Column(
        modifier = modifier
            .clip(MaterialTheme.shapes.large)
            .clickable {
                // 已经选中的那张不重复播动画，点了也什么都不用变
                if (selected) return@clickable
                if (reveal == null || sameLook) {
                    onClick()
                } else {
                    // 目标是深色就向外扩，目标是浅色就向内收（和原型同一条规则）
                    reveal.revealFrom(
                        originInWindow = centerInWindow,
                        toDark = switchToDark,
                    ) { onClick() }
                }
            }
            .padding(vertical = 2.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(PreviewAspectRatio)
                .onGloballyPositioned { centerInWindow = it.boundsInWindow().center }
                // 选中环画在预览外面，中间留一道空隙，预览本身不被压窄
                .border(
                    width = PreviewRingWidth,
                    color = if (selected) {
                        MaterialTheme.colorScheme.primary
                    } else {
                        Color.Transparent
                    },
                    shape = PreviewRingShape,
                )
                .padding(PreviewRingGap)
                .clip(PreviewShape),
        ) {
            ThemePreview(theme = theme, modifier = Modifier.fillMaxSize())
        }
        Text(
            text = stringResource(theme.titleRes()),
            style = MaterialTheme.typography.labelLarge,
            color = if (selected) {
                MaterialTheme.colorScheme.primary
            } else {
                MaterialTheme.colorScheme.onSurfaceVariant
            },
            modifier = Modifier.padding(top = 9.dp),
        )
    }
}

/**
 * 预览里的示意界面：底色、两条灰块、右下角一个色点。
 *
 * 三种模式画的是同一张图的三套配色，所以浅色/深色用固定值——
 * 它们预览的正是"另一种模式"，不能跟着当前主题走。
 */
@Composable
private fun ThemePreview(theme: AppTheme, modifier: Modifier) {
    val light = theme == AppTheme.LIGHT || theme == AppTheme.SYSTEM
    Canvas(modifier) {
        // 跟随系统：左上浅、右下深，沿对角线切开
        if (theme == AppTheme.SYSTEM) {
            drawRect(PreviewLightSurface)
            val split = Path().apply {
                moveTo(size.width, 0f)
                lineTo(size.width, size.height)
                lineTo(0f, size.height)
                close()
            }
            drawPath(split, PreviewDarkSurface)
        } else if (light) {
            drawRect(PreviewLightSurface)
        } else {
            drawRect(PreviewDarkSurface)
        }

        // 两条示意文字，长度不同才像真的文案
        val barHeight = size.height * 0.075f
        val barRadius = CornerRadius(barHeight / 2f)
        val barLeft = size.width * 0.16f
        val barTop = size.height * 0.2f
        listOf(0.46f, 0.32f).forEachIndexed { index, widthRatio ->
            drawRoundRect(
                color = if (light) PreviewLightBar else PreviewDarkBar,
                topLeft = Offset(barLeft, barTop + index * barHeight * 2.4f),
                size = Size(size.width * widthRatio, barHeight),
                cornerRadius = barRadius,
            )
        }

        // 右下角的示意色点：坐在哪一半配色上，就用那一半的强调色
        drawCircle(
            color = if (theme == AppTheme.LIGHT) PreviewLightAccent else PreviewDarkAccent,
            radius = size.minDimension * 0.085f,
            center = Offset(size.width * 0.76f, size.height * 0.73f),
        )

        // 浅色预览是白底白卡，用细边把轮廓拉出来
        drawRoundRect(
            color = if (light) PreviewLightEdge else PreviewDarkEdge,
            cornerRadius = CornerRadius(size.minDimension * 0.06f),
            style = Stroke(width = PreviewEdgeWidth.toPx()),
        )
    }
}


/** 预览色板：浅色/深色两套固定值，和原型的两套配色一致。 */
private val PreviewLightSurface = Color(0xFFFFFFFF)
private val PreviewLightEdge = Color(0xFFE7E8EE)
private val PreviewLightBar = Color(0xFF7A7D8C)
private val PreviewLightAccent = Color(0xFF4F46E5)
private val PreviewDarkSurface = Color(0xFF171925)
private val PreviewDarkEdge = Color(0xFF262938)
private val PreviewDarkBar = Color(0xFF8C90A6)
private val PreviewDarkAccent = Color(0xFFA5B4FC)
private val PreviewAspectRatio = 1.55f
private val PreviewRingWidth = 2.dp
private val PreviewRingGap = 4.dp
private val PreviewEdgeWidth = 1.dp
private val PreviewShape = RoundedCornerShape(12.dp)
private val PreviewRingShape = RoundedCornerShape(16.dp)

@Composable
private fun SettingsMenuRow(
    @DrawableRes icon: Int,
    title: String,
    onClick: () -> Unit,
    trailing: String? = null,
    /** 右侧用提醒样式的标签（例如「未配置」），而不是普通说明文字。 */
    warn: Boolean = false,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp)
            .heightIn(min = 60.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        SettingsIconTile(icon = icon)
        Text(
            text = title,
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier
                .weight(1f)
                .padding(start = 14.dp),
        )
        if (trailing != null) {
            if (warn) {
                // 原型里「未配置」是琥珀色的提示标签；主题没有这一对语义色，按明暗固定用原型那两套值
                val darkSurface = MaterialTheme.colorScheme.background.luminance() < 0.5f
                Text(
                    text = trailing,
                    style = MaterialTheme.typography.labelMedium,
                    color = if (darkSurface) Color(0xFFFBBF6A) else Color(0xFFB45309),
                    modifier = Modifier
                        .background(
                            color = if (darkSurface) Color(0xFF3A2D18) else Color(0xFFFEF3E2),
                            shape = RoundedCornerShape(99.dp),
                        )
                        .padding(horizontal = 10.dp, vertical = 2.dp),
                )
            } else {
                Text(
                    text = trailing,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        Icon(
            imageVector = Icons.AutoMirrored.Filled.KeyboardArrowRight,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier
                .padding(start = 8.dp)
                .size(18.dp),
        )
    }
}

/** 语言：跟随系统 / 中文 / English，选中后 Activity 重建并换文案。 */
/** 模型配置：协议、Base URL、模型名与 API Key，保存后回到设置菜单。 */
@Composable
private fun ModelProviderPage(
    config: ChatProviderConfig,
    onLoadReasoningEffortTable: (String, String, String) -> ChatReasoningEffortTable,
    onSave: (ChatProviderConfig) -> Unit,
) {
    var draft by remember(config) { mutableStateOf(config) }
    val effortTable = remember(draft.protocol, draft.baseUrl, draft.model) {
        onLoadReasoningEffortTable(draft.protocol, draft.baseUrl, draft.model)
    }
    val selectedEffort = draft.reasoningEffort
        .takeIf { value -> effortTable.options.any { it.value == value } }
        ?: effortTable.defaultValue
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .imePadding(),
    ) {
        SettingsHeader(title = stringResource(R.string.settings_model_provider))
        Column(
            modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                text = stringResource(R.string.settings_model_protocol),
                style = MaterialTheme.typography.labelLarge,
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf("openai", "anthropic", "gemini").forEach { protocol ->
                    FilterChip(
                        selected = draft.protocol == protocol,
                        onClick = { draft = draft.copy(protocol = protocol) },
                        label = { Text(protocol) },
                    )
                }
            }
            OutlinedTextField(
                value = draft.baseUrl,
                onValueChange = { draft = draft.copy(baseUrl = it) },
                label = { Text(stringResource(R.string.settings_model_base_url)) },
                placeholder = { Text("https://api.deepseek.com") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = draft.model,
                onValueChange = { draft = draft.copy(model = it) },
                label = { Text(stringResource(R.string.settings_model_name)) },
                placeholder = { Text("deepseek-flash") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            if (effortTable.options.isNotEmpty()) {
                Text(
                    text = stringResource(R.string.settings_model_reasoning_effort),
                    style = MaterialTheme.typography.labelLarge,
                )
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    effortTable.options.forEach { option ->
                        FilterChip(
                            selected = selectedEffort == option.value,
                            onClick = { draft = draft.copy(reasoningEffort = option.value) },
                            label = { Text(option.label) },
                        )
                    }
                }
            }
            OutlinedTextField(
                value = draft.apiKey,
                onValueChange = { draft = draft.copy(apiKey = it) },
                label = { Text(stringResource(R.string.settings_model_api_key)) },
                placeholder = { Text("sk-...") },
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                modifier = Modifier.fillMaxWidth(),
            )
            Text(
                text = stringResource(R.string.settings_model_hint),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Button(
                onClick = {
                    onSave(
                        draft.copy(
                            protocol = draft.protocol.trim(),
                            baseUrl = draft.baseUrl.trim(),
                            model = draft.model.trim(),
                            apiKey = draft.apiKey.trim(),
                            reasoningEffort = selectedEffort,
                        ),
                    )
                },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
            ) {
                Text(stringResource(R.string.settings_model_save))
            }
        }
    }
}

@Composable
private fun LanguagePage(
    language: AppLanguage,
    onSelect: (AppLanguage) -> Unit,
) {
    Column(Modifier.fillMaxSize()) {
        SettingsHeader(title = stringResource(R.string.settings_language))
        Column(
            modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 26.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            AppLanguage.entries.forEach { option ->
                SettingsOptionRow(
                    title = stringResource(option.titleRes()),
                    description = stringResource(option.descRes()),
                    selected = option == language,
                    onClick = { onSelect(option) },
                )
            }
        }
    }
}

/** 导航样式：选中即生效并保存。 */
@Composable
private fun NavigationStylePage(
    style: NavigationStyle,
    onSelect: (NavigationStyle) -> Unit,
) {
    Column(Modifier.fillMaxSize()) {
        SettingsHeader(title = stringResource(R.string.settings_navigation_style))
        Column(
            // 与语言页一致：留出与顶部设置悬浮按钮的间距，卡片高度和起始位置对齐
            modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 26.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            NavigationStyle.entries.forEach { option ->
                SettingsOptionRow(
                    title = stringResource(option.titleRes()),
                    description = stringResource(option.descRes()),
                    selected = option == style,
                    onClick = { onSelect(option) },
                )
            }
        }
    }
}

/**
 * 检查更新：原型把整件事收在一条流水线上——大花、一句标题、一句说明、一张说明卡、底部一个按钮，
 * 检查、发现新版本、下载、安装都在这一页里走完，标题与按钮随状态变。
 *
 * 进页面仍然不自动请求网络：先摆出「检查更新 / 当前版本」，点主按钮才真的去查。
 */
@Composable
private fun UpdatePage(
    check: UpdateCheckUi,
    install: UpdateInstallUi,
    currentVersion: String,
    onCheck: () -> Unit,
    onDownload: () -> Unit,
    onCancelDownload: () -> Unit,
    onInstall: (String) -> Unit,
    onLater: () -> Unit,
) {
    val context = LocalContext.current
    val available = check as? UpdateCheckUi.Available
    val downloading = install as? UpdateInstallUi.Downloading
    val readyPath = (install as? UpdateInstallUi.Ready)?.path
    val version = currentVersion.ifBlank { "—" }

    // 下载阶段盖过检查结果：标题与说明只讲进度，不再重复版本号
    val title: String
    val description: String
    when {
        downloading != null -> {
            title = stringResource(R.string.settings_update_downloading_title)
            description = downloading.progressText()
        }

        readyPath != null -> {
            title = stringResource(R.string.settings_update_ready_title)
            description = stringResource(R.string.settings_update_ready_desc)
        }

        available != null -> {
            title = stringResource(R.string.settings_update_available, available.info.latestVersion)
            description = stringResource(R.string.settings_update_current, version)
        }

        check is UpdateCheckUi.Checking -> {
            title = stringResource(R.string.settings_update_checking_title)
            description = stringResource(R.string.settings_update_waiting)
        }

        check is UpdateCheckUi.UpToDate -> {
            title = stringResource(R.string.settings_update_latest)
            description = stringResource(R.string.settings_update_current, version)
        }

        check is UpdateCheckUi.Failed -> {
            title = stringResource(R.string.settings_update_failed)
            description = check.error.toHomeUiText().asString(context)
        }

        else -> {
            title = stringResource(R.string.settings_update_idle_title)
            description = stringResource(R.string.settings_update_current, version)
        }
    }

    // 主按钮：同一个位置轮流承担 检查 / 更新 / 安装 / 打开发布页
    val mainLabel: String
    val mainEnabled: Boolean
    val onMain: () -> Unit
    when {
        readyPath != null -> {
            mainLabel = stringResource(R.string.settings_update_install)
            mainEnabled = true
            onMain = { onInstall(readyPath) }
        }

        downloading != null -> {
            mainLabel = stringResource(R.string.settings_update_downloading_button)
            mainEnabled = false
            onMain = {}
        }

        available != null && available.info.canInstallInApp -> {
            mainLabel = stringResource(R.string.settings_update_update_now)
            mainEnabled = true
            onMain = onDownload
        }

        // 发布没带安装包：只能去发布页手动下载
        available != null -> {
            mainLabel = stringResource(R.string.settings_update_open_release)
            mainEnabled = true
            onMain = { context.startActivity(Intent(Intent.ACTION_VIEW, available.info.releaseUrl.toUri())) }
        }

        check is UpdateCheckUi.Checking -> {
            mainLabel = stringResource(R.string.settings_update_checking_button)
            mainEnabled = false
            onMain = {}
        }

        else -> {
            mainLabel = stringResource(
                if (check is UpdateCheckUi.UpToDate) {
                    R.string.settings_update_recheck
                } else {
                    R.string.settings_update_check_again
                },
            )
            mainEnabled = true
            onMain = onCheck
        }
    }

    // 次按钮只有两种：下载中给「取消」，发现新版本时给「稍后再说」
    val secondaryLabel: String?
    val onSecondary: () -> Unit
    when {
        downloading != null -> {
            secondaryLabel = stringResource(R.string.settings_update_cancel)
            onSecondary = onCancelDownload
        }

        available != null && install is UpdateInstallUi.Idle -> {
            secondaryLabel = stringResource(R.string.settings_update_later)
            onSecondary = onLater
        }

        // 下载没成：给一条去发布页手动下载的路
        available != null && install is UpdateInstallUi.Failed -> {
            secondaryLabel = stringResource(R.string.settings_update_open_release)
            onSecondary = {
                context.startActivity(Intent(Intent.ACTION_VIEW, available.info.releaseUrl.toUri()))
            }
        }

        else -> {
            secondaryLabel = null
            onSecondary = {}
        }
    }

    Column(Modifier.fillMaxSize()) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
                .padding(horizontal = 20.dp)
                .verticalScroll(rememberScrollState()),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Spacer(Modifier.height(36.dp))
            // 检查中让花慢慢转，和原型一样把「在忙」讲在动作上
            JasmineFlower(
                modifier = Modifier.size(112.dp),
                spin = check is UpdateCheckUi.Checking,
            )
            Text(
                text = title,
                style = MaterialTheme.typography.titleLarge.copy(
                    fontFamily = FontFamily.Serif,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 22.sp,
                ),
                textAlign = TextAlign.Center,
                modifier = Modifier.padding(top = 20.dp),
            )
            Text(
                text = description,
                style = MaterialTheme.typography.bodyMedium,
                color = if (check is UpdateCheckUi.Failed || install is UpdateInstallUi.Failed) {
                    MaterialTheme.colorScheme.error
                } else {
                    MaterialTheme.colorScheme.onSurfaceVariant
                },
                textAlign = TextAlign.Center,
                modifier = Modifier.padding(top = 6.dp),
            )
            // 下载失败与检查失败一样，原因直接写在说明下面
            if (install is UpdateInstallUi.Failed) {
                Text(
                    text = install.error.toHomeUiText().asString(context),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.error,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.padding(top = 4.dp),
                )
            }

            if (available != null) {
                ReleaseNotesCard(info = available.info)
            }
            Spacer(Modifier.height(20.dp))
        }

        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 22.dp),
        ) {
            if (downloading != null) {
                UpdateProgressBar(downloading = downloading)
                Spacer(Modifier.height(14.dp))
            }
            Button(
                onClick = onMain,
                enabled = mainEnabled,
                shape = CircleShape,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(50.dp),
            ) {
                Text(text = mainLabel, style = MaterialTheme.typography.titleSmall)
            }
            if (secondaryLabel != null) {
                TextButton(
                    onClick = onSecondary,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(top = 4.dp),
                ) {
                    Text(
                        text = secondaryLabel,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
    }
}

/** 更新内容卡：发布说明按行拆成条目，首行的版本标题与正文里的「- 」标记都不再重复出现。 */
@Composable
private fun ReleaseNotesCard(info: AppUpdateInfo) {
    val lines = info.releaseNotes.toNoteLines(info.releaseTitle)
    Surface(
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        border = BorderStroke(CardBorderWidth, MaterialTheme.colorScheme.outlineVariant),
        modifier = Modifier
            .fillMaxWidth()
            .padding(top = 24.dp),
    ) {
        Column(Modifier.padding(horizontal = 18.dp, vertical = 16.dp)) {
            Text(
                text = stringResource(R.string.settings_update_notes),
                style = MaterialTheme.typography.titleSmall,
            )
            if (lines.isEmpty()) {
                Text(
                    text = stringResource(R.string.settings_update_no_notes),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(top = 6.dp),
                )
            }
            lines.forEach { line ->
                Row(Modifier.padding(top = 6.dp)) {
                    Text(
                        text = "•",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(end = 7.dp),
                    )
                    Text(
                        text = line,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }
    }
}

/** 说明正文切成条目：去空行、去 markdown 的列表符号、去掉与标题重复的那一行。 */
private fun String.toNoteLines(title: String): List<String> = lineSequence()
    .map { it.trim().removePrefix("- ").removePrefix("* ").trim() }
    .filter { it.isNotEmpty() && it != title }
    .toList()

/** 下载进度条：知道总大小时按比例走，不知道时退回不确定态。 */
@Composable
private fun UpdateProgressBar(downloading: UpdateInstallUi.Downloading) {
    val fraction = downloading.fractionOrNull()
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(6.dp)
            .clip(RoundedCornerShape(9.dp))
            .background(MaterialTheme.colorScheme.surfaceVariant),
    ) {
        if (fraction != null) {
            Box(
                modifier = Modifier
                    .fillMaxWidth(fraction)
                    .fillMaxHeight()
                    .background(MaterialTheme.colorScheme.primary),
            )
        } else {
            LinearProgressIndicator(
                modifier = Modifier.fillMaxSize(),
                color = MaterialTheme.colorScheme.primary,
                trackColor = Color.Transparent,
            )
        }
    }
}

/** 进度文案：知道总量就说百分比，不知道就说已经下了多少。 */
@Composable
private fun UpdateInstallUi.Downloading.progressText(): String {
    val total = totalBytes
    return if (total != null && total > 0) {
        val percent = (downloadedBytes * 100 / total).coerceIn(0, 100)
        stringResource(R.string.settings_update_progress_done, percent)
    } else {
        stringResource(
            R.string.settings_update_progress_unknown,
            downloadedBytes / (1024.0 * 1024.0),
        )
    }
}

private fun UpdateInstallUi.Downloading.fractionOrNull(): Float? {
    val total = totalBytes ?: return null
    if (total <= 0) return null
    return (downloadedBytes.toFloat() / total).coerceIn(0f, 1f)
}

/**
 * 关于：原型是一张展示页——花、名字、一句话、版本，两张分组卡片，
 * 页脚是技术栈的循环滚动条。页头不再写「关于」，品牌直接占住上半屏。
 *
 * 版本号与检查更新的状态都来自首页状态，这里只负责展示与跳转。
 */
@Composable
private fun AboutPage(
    currentVersion: String,
    check: UpdateCheckUi,
    onOpenUpdate: () -> Unit,
) {
    val context = LocalContext.current

    // 上下两块：内容区可滚动并吃掉剩余高度，页脚贴住屏幕底部（原型里就是这么摆的）
    Column(
        modifier = Modifier.fillMaxSize(),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
                .verticalScroll(rememberScrollState()),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            AboutHero(currentVersion = currentVersion)

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(start = 20.dp, end = 20.dp, bottom = 20.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                AboutGroup {
                    AboutRow(
                        title = stringResource(R.string.settings_update),
                        trailing = check.trailingLabel(),
                        onClick = onOpenUpdate,
                    )
                    AboutDivider()
                    AboutRow(
                        title = stringResource(R.string.settings_about_feedback),
                        onClick = { context.openUrl("$REPOSITORY_URL/issues") },
                    )
                }
                AboutGroup {
                    AboutRow(
                        title = stringResource(R.string.settings_about_repository),
                        onClick = { context.openUrl(REPOSITORY_URL) },
                    )
                    AboutDivider()
                    AboutRow(
                        title = stringResource(R.string.settings_about_releases),
                        onClick = { context.openUrl("$REPOSITORY_URL/releases") },
                    )
                }
                TechMarquee(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(top = 8.dp),
                )
            }
        }

        Text(
            text = stringResource(R.string.settings_about_footer),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = 8.dp, bottom = 22.dp),
        )
    }
}

/** 页头：花、名字、一句话、版本，竖向居中；上面留出悬浮返回按钮的位置。 */
@Composable
private fun AboutHero(currentVersion: String) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(top = 44.dp, bottom = 28.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        JasmineFlower(modifier = Modifier.size(112.dp))
        Text(
            text = stringResource(R.string.settings_about_app_name),
            style = MaterialTheme.typography.headlineLarge.copy(
                fontFamily = FontFamily.Serif,
                fontWeight = FontWeight.SemiBold,
                fontSize = 34.sp,
                // 原型里的标题是 0.2em 字距，拉开一点才像一行招牌
                letterSpacing = 0.2.em,
            ),
            // 字距在最后一个字后面也留了一份，往右挪半格才真正居中
            modifier = Modifier.padding(top = 12.dp, start = 3.dp),
        )
        Text(
            text = stringResource(R.string.settings_about_tagline),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 6.dp),
        )
        Text(
            text = stringResource(
                R.string.settings_about_version,
                currentVersion.ifBlank { "—" },
            ),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 6.dp),
        )
    }
}

/**
 * 六瓣白花：同一片花瓣绕中心转六次，中间一颗花蕊。
 *
 * 花瓣路径取自原型那张 SVG（128 见方），按实际尺寸等比缩放，
 * 放到 112dp 或再小一点都还是同一个形状。
 * 进场从 0.4 倍、逆时针 50° 的位置绽开；系统关掉动画时这一下会直接到终点。
 */
@Composable
private fun JasmineFlower(
    modifier: Modifier = Modifier,
    /** 检查中让花一直转：转两圈半的时间足够看清「还在忙」。 */
    spin: Boolean = false,
) {
    val growth = remember { Animatable(0f) }
    LaunchedEffect(growth) {
        growth.animateTo(
            targetValue = 1f,
            animationSpec = tween(
                durationMillis = 1000,
                easing = CubicBezierEasing(0.2f, 0.8f, 0.3f, 1f),
            ),
        )
    }
    val spinAngle = if (spin) {
        val transition = rememberInfiniteTransition(label = "flower-spin")
        val angle by transition.animateFloat(
            initialValue = 0f,
            targetValue = 360f,
            animationSpec = infiniteRepeatable(
                animation = tween(durationMillis = 2_400, easing = LinearEasing),
                repeatMode = RepeatMode.Restart,
            ),
            label = "flower-spin-angle",
        )
        angle
    } else {
        0f
    }

    Image(
        painter = painterResource(R.drawable.jasmine_flower),
        contentDescription = null,
        modifier = modifier.graphicsLayer {
            val scale = 0.4f + 0.6f * growth.value
            scaleX = scale
            scaleY = scale
            rotationZ = -50f * (1f - growth.value) + spinAngle
            alpha = growth.value
        },
    )
}

/** 一组行合在一张卡片里：圆角与描边同设置页的其它卡片一致。 */
@Composable
private fun AboutGroup(content: @Composable ColumnScope.() -> Unit) {
    Surface(
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        border = BorderStroke(CardBorderWidth, MaterialTheme.colorScheme.outlineVariant),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(content = content)
    }
}

/** 组内的一条：标题靠左，可选的说明文字与箭头靠右。 */
@Composable
private fun AboutRow(
    title: String,
    onClick: () -> Unit,
    trailing: String? = null,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 18.dp)
            .heightIn(min = 54.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = title,
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.weight(1f),
        )
        if (trailing != null) {
            Text(
                text = trailing,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(end = 8.dp),
            )
        }
        Icon(
            imageVector = Icons.AutoMirrored.Filled.KeyboardArrowRight,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(18.dp),
        )
    }
}

@Composable
private fun AboutDivider() {
    HorizontalDivider(
        thickness = CardBorderWidth,
        color = MaterialTheme.colorScheme.outlineVariant,
        modifier = Modifier.padding(start = 18.dp),
    )
}

/**
 * 技术栈条：一屏放不下就匀速往左走，走完一整份再接下一份，看不出起点。
 *
 * 用无限循环动画而不是自己排帧：Compose 的测试时钟认识这类动画，
 * 界面测试不会因为它一直「没闲着」而等不到静止。
 */
@Composable
private fun TechMarquee(modifier: Modifier = Modifier) {
    var copyWidth by remember { mutableFloatStateOf(0f) }
    val speedPerSecond = with(LocalDensity.current) { MarqueeSpeed.toPx() }
    // 走完一整份的时间由量到的宽度决定，所以宽度变了动画会重新起跑；
    // 还没量到宽度时按最短时长走，避免一上来闪一下
    val durationMillis = ((copyWidth / speedPerSecond) * 1000f).toInt()
        .coerceIn(MinimumMarqueeMillis, Int.MAX_VALUE)
    val transition = rememberInfiniteTransition(label = "tech-marquee")
    val progress by transition.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = durationMillis, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "tech-marquee-progress",
    )
    val scrollState = rememberScrollState()

    Column(modifier) {
        Text(
            text = stringResource(R.string.settings_about_tech),
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
            modifier = Modifier.fillMaxWidth(),
        )
        // 横向滚动容器只借它「按内容自然宽度测量、超出裁掉」：手势关掉，位移交给动画。
        // 从最左边开始排，屏宽放不下的部分往右延伸，左移时才依次露出后面的技术。
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = 10.dp)
                .horizontalScroll(scrollState, enabled = false),
        ) {
            Row(
                modifier = Modifier.offset {
                    // 在排版阶段读动画值：整条只是平移，不需要每帧重组
                    IntOffset(-(progress * copyWidth).roundToInt(), 0)
                },
            ) {
                repeat(MarqueeCopies) { index ->
                    TechRow(
                        modifier = if (index == 0) {
                            Modifier.onGloballyPositioned { copyWidth = it.size.width.toFloat() }
                        } else {
                            Modifier
                        },
                    )
                }
            }
        }
    }
}

@Composable
private fun TechRow(modifier: Modifier = Modifier) {
    Row(
        modifier = modifier
            .height(52.dp)
            .padding(horizontal = 14.dp),
        horizontalArrangement = Arrangement.spacedBy(26.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Tech.entries.forEach { tech ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                TechGlyph(tech = tech, modifier = Modifier.size(20.dp))
                Text(
                    text = tech.label,
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    modifier = Modifier.padding(start = 7.dp),
                )
            }
        }
    }
}

/** 每项技术一个手绘小图标，路径照抄原型里留下的那几个。 */
@Composable
private fun TechGlyph(tech: Tech, modifier: Modifier = Modifier) {
    val color = MaterialTheme.colorScheme.onSurfaceVariant
    Canvas(modifier) {
        val unit = size.minDimension / GlyphViewBox
        val pen = Stroke(width = 1.7f * unit, cap = StrokeCap.Round, join = StrokeJoin.Round)
        fun line(x1: Float, y1: Float, x2: Float, y2: Float): Path = Path().apply {
            moveTo(x1 * unit, y1 * unit)
            lineTo(x2 * unit, y2 * unit)
        }

        when (tech) {
            Tech.KOTLIN -> {
                drawPath(line(7f, 4f, 2f, 9f), color, style = pen)
                drawPath(line(2f, 9f, 7f, 14f), color, style = pen)
                drawPath(line(11f, 4f, 16f, 9f), color, style = pen)
                drawPath(line(16f, 9f, 11f, 14f), color, style = pen)
            }

            Tech.COMPOSE -> {
                drawPath(
                    path = Path().apply {
                        moveTo(9f * unit, 2f * unit)
                        lineTo(16f * unit, 6f * unit)
                        lineTo(9f * unit, 10f * unit)
                        lineTo(2f * unit, 6f * unit)
                        close()
                    },
                    color = color,
                    style = pen,
                )
                drawPath(line(2f, 9.5f, 9f, 13.5f), color, style = pen)
                drawPath(line(9f, 13.5f, 16f, 9.5f), color, style = pen)
                drawPath(line(2f, 13f, 9f, 17f), color, style = pen)
                drawPath(line(9f, 17f, 16f, 13f), color, style = pen)
            }

            Tech.RAPFI -> {
                // 斜向三颗棋子，表示五子连珠
                drawCircle(
                    color = color,
                    radius = 2.2f * unit,
                    center = Offset(4f * unit, 13f * unit),
                    style = pen,
                )
                drawCircle(
                    color = color,
                    radius = 2.2f * unit,
                    center = Offset(9f * unit, 9f * unit),
                    style = pen,
                )
                drawCircle(
                    color = color,
                    radius = 2.2f * unit,
                    center = Offset(14f * unit, 5f * unit),
                    style = pen,
                )
            }

            Tech.CPP -> {
                // 代码尖括号 </>，表示 JNI 后面的 C++ 引擎
                drawPath(line(7f, 4f, 2.5f, 9f), color, style = pen)
                drawPath(line(2.5f, 9f, 7f, 14f), color, style = pen)
                drawPath(line(11f, 4f, 15.5f, 9f), color, style = pen)
                drawPath(line(15.5f, 9f, 11f, 14f), color, style = pen)
                drawPath(line(9f, 15.5f, 9f, 2.5f), color, style = pen)
            }
        }
    }
}

/** 检查更新那一行的右侧说明：没查过就什么都不写。 */
@Composable
private fun UpdateCheckUi.trailingLabel(): String? = when (this) {
    UpdateCheckUi.Idle -> null
    UpdateCheckUi.Checking -> stringResource(R.string.settings_update_checking)
    UpdateCheckUi.UpToDate -> stringResource(R.string.settings_about_update_latest)
    is UpdateCheckUi.Available -> stringResource(
        R.string.settings_about_update_available,
        info.latestVersion,
    )
    is UpdateCheckUi.Failed -> stringResource(R.string.settings_update_failed)
}

/** 关于页列出的技术栈；名字与图标一一对应。 */
private enum class Tech(val label: String) {
    KOTLIN("Kotlin"),
    COMPOSE("Jetpack Compose"),
    RAPFI("Rapfi"),
    CPP("C++ / JNI"),
}

// 花瓣与花蕊的颜色写在 jasmine_flower.xml 里，和源文件 moli-jasmine.svg 一一对应
private const val GlyphViewBox = 18f

/** 技术条慢悠悠地过：每秒 14dp，读完一项还有时间等下一项。 */
private val MarqueeSpeed = 14.dp

/** 还没量到内容宽度前先按这个时长走一遍，不会一上来就飞快闪过。 */
private const val MinimumMarqueeMillis = 30_000
private const val MarqueeCopies = 3

/** 打开外部链接；没有浏览器时不至于把界面搞崩。 */
private fun android.content.Context.openUrl(url: String) {
    try {
        startActivity(Intent(Intent.ACTION_VIEW, url.toUri()))
    } catch (error: android.content.ActivityNotFoundException) {
        // 没有能处理这个链接的应用：静默放弃，不要因为点了一条外链崩溃
        android.util.Log.w("SettingsScreen", "no activity for ${error.message}")
    }
}

/** 仓库地址：关于页与技术信息都指这里，换仓库只改这一处。 */
private const val REPOSITORY_URL = "https://github.com/haiyutian25/jasmine2"

@Composable
private fun SettingsOptionRow(
    title: String,
    description: String,
    selected: Boolean,
    onClick: () -> Unit,
) {
    Surface(
        onClick = onClick,
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        border = BorderStroke(
            width = CardBorderWidth,
            color = if (selected) {
                MaterialTheme.colorScheme.primary
            } else {
                MaterialTheme.colorScheme.outlineVariant
            },
        ),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 18.dp, vertical = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Text(text = title, style = MaterialTheme.typography.titleMedium)
                Text(
                    text = description,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(top = 4.dp),
                )
            }
            if (selected) {
                Box(
                    modifier = Modifier
                        .size(24.dp)
                        .background(MaterialTheme.colorScheme.primary, CircleShape),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Filled.Check,
                        contentDescription = stringResource(R.string.settings_selected),
                        tint = MaterialTheme.colorScheme.onPrimary,
                        modifier = Modifier.size(16.dp),
                    )
                }
            } else {
                // 未选中时占同宽，避免文字换行位置跳动
                Box(Modifier.width(24.dp))
            }
        }
    }
}

@Composable
internal fun SettingsHeader(title: String) {
    Text(
        text = title,
        style = MaterialTheme.typography.titleLarge,
        // 右侧留出悬浮返回按钮的位置
        modifier = Modifier
            .fillMaxWidth()
            .padding(start = 20.dp, end = 76.dp, top = 14.dp, bottom = 10.dp),
    )
}

@StringRes
internal fun AppTheme.titleRes(): Int = when (this) {
    AppTheme.SYSTEM -> R.string.settings_theme_system
    AppTheme.LIGHT -> R.string.settings_theme_light
    AppTheme.DARK -> R.string.settings_theme_dark
}

@StringRes
internal fun AppLanguage.titleRes(): Int = when (this) {
    AppLanguage.SYSTEM -> R.string.settings_language_system
    AppLanguage.CHINESE -> R.string.settings_language_chinese
    AppLanguage.ENGLISH -> R.string.settings_language_english
}

@StringRes
private fun AppLanguage.descRes(): Int = when (this) {
    AppLanguage.SYSTEM -> R.string.settings_language_system_desc
    AppLanguage.CHINESE -> R.string.settings_language_chinese_desc
    AppLanguage.ENGLISH -> R.string.settings_language_english_desc
}

@StringRes
internal fun NavigationStyle.titleRes(): Int = when (this) {
    NavigationStyle.SPRING -> R.string.settings_nav_spring
    NavigationStyle.LIQUID -> R.string.settings_nav_liquid
}

@StringRes
private fun NavigationStyle.descRes(): Int = when (this) {
    NavigationStyle.SPRING -> R.string.settings_nav_spring_desc
    NavigationStyle.LIQUID -> R.string.settings_nav_liquid_desc
}
