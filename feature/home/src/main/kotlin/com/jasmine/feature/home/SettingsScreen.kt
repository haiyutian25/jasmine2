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
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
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
import com.jasmine.domain.model.AppLanguage
import com.jasmine.domain.model.AppTheme
import com.jasmine.domain.model.AppUpdateInfo
import com.jasmine.domain.model.ChatCompactionSettings
import com.jasmine.domain.model.ChatModelProfile
import com.jasmine.domain.model.NavigationStyle
import kotlin.math.roundToInt

/** 菜单卡片的细描边宽度。 */
private val CardBorderWidth = 1.dp

// 列表末尾留出悬浮导航所占的空间，最后一项可以完整滚到导航上方。
internal val SettingsListPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 92.dp)
internal val SettingsCardShape = RoundedCornerShape(20.dp)

/** 设置页内部的子页面。 */
internal enum class SettingsPage {
    MENU,
    LANGUAGE,
    NAVIGATION_STYLE,
    PREVIEW,
    MODEL_PROVIDER,
    CONTEXT,
    LINUX,
    UPDATE,
    ABOUT,
    CRASH_LOG,
    APP_LOGS,
}

/**
 * 设置：一个菜单页 + 每个功能一个子页面。
 *
 * 设置浮层保留底下的聊天页。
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
    onSaveModelProfile: (ChatModelProfile, String?) -> Unit,
    onDeleteModelProfile: (String) -> Unit,
    onExportCrashLogs: () -> Unit,
    onExportAppLogs: () -> Unit,
    onRefreshAppLogs: () -> Unit,
    onSaveCompaction: (String, ChatCompactionSettings) -> Unit,
    initialPage: SettingsPage = SettingsPage.MENU,
) {
    var page by rememberSaveable { mutableStateOf(initialPage) }
    val menuScroll = rememberScrollState()
    // 子页面回菜单，菜单退出设置；系统返回键与悬浮按钮走同一条路径。
    val onUp: () -> Unit = { if (page == initialPage) onBack() else page = initialPage }

    BackHandler(onBack = onUp)

    Surface(
        modifier = Modifier.fillMaxSize(),
        // 页面底色与主题一致，卡片才像浮在页面上
        color = MaterialTheme.colorScheme.background,
    ) {
        Box(Modifier.fillMaxSize()) {
            // 设置页以覆盖层方式显示在聊天页上方：空白区域也要拦截点击，避免误触到下层聊天界面。
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .pointerInput(Unit) {
                        awaitPointerEventScope {
                            while (true) {
                                awaitPointerEvent().changes.forEach { it.consume() }
                            }
                        }
                    },
            )
            Column(Modifier.fillMaxSize().statusBarsPadding()) {
                when (page) {
                    SettingsPage.MENU -> SettingsMenuPage(
                        state = state,
                        scroll = menuScroll,
                        onSelectAppTheme = onSelectAppTheme,
                        onOpenLanguage = { page = SettingsPage.LANGUAGE },
                        onOpenNavigation = { page = SettingsPage.NAVIGATION_STYLE },
                        onOpenPreview = { page = SettingsPage.PREVIEW },
                        onOpenModelProvider = { page = SettingsPage.MODEL_PROVIDER },
                        onOpenContext = { page = SettingsPage.CONTEXT },
                        onOpenLinux = { page = SettingsPage.LINUX },
                        onOpenUpdate = { page = SettingsPage.UPDATE },
                        onOpenAbout = { page = SettingsPage.ABOUT },
                        onOpenCrashLog = { page = SettingsPage.CRASH_LOG },
                        onOpenAppLogs = { page = SettingsPage.APP_LOGS },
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

                    SettingsPage.MODEL_PROVIDER -> ModelConfigPage(
                        profiles = state.modelProfiles,
                        activeModel = state.config.model,
                        onSave = onSaveModelProfile,
                        onDelete = onDeleteModelProfile,
                    )

                    SettingsPage.LINUX -> LinuxSettingsRoute()
                    SettingsPage.CONTEXT -> ContextSettingsPage(
                        profile = state.activeProfile,
                        onSave = onSaveCompaction,
                        onOpenModels = { page = SettingsPage.MODEL_PROVIDER },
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

                    SettingsPage.CRASH_LOG -> CrashLogPage(
                        reports = state.crashReports,
                        onExport = onExportCrashLogs,
                    )

                    SettingsPage.APP_LOGS -> AppLogPage(
                        files = state.appLogFiles,
                        engineInfo = state.logEngineInfo,
                        onExport = onExportAppLogs,
                        onRefresh = onRefreshAppLogs,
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

@Composable
private fun SettingsMenuPage(
    state: HomeUiState,
    scroll: ScrollState,
    onSelectAppTheme: (AppTheme) -> Unit,
    onOpenLanguage: () -> Unit,
    onOpenNavigation: () -> Unit,
    onOpenPreview: () -> Unit,
    onOpenModelProvider: () -> Unit,
    onOpenContext: () -> Unit,
    onOpenLinux: () -> Unit,
    onOpenUpdate: () -> Unit,
    onOpenAbout: () -> Unit,
    onOpenCrashLog: () -> Unit,
    onOpenAppLogs: () -> Unit,
) {
    SettingsMenuLayout(title = stringResource(R.string.settings_title)) {
        Column(
            Modifier.fillMaxSize().verticalScroll(scroll).padding(SettingsListPadding),
        ) {
            ModelServiceEntry(model = state.config.model, onClick = onOpenModelProvider)

            SettingsSectionLabel(stringResource(R.string.settings_section_appearance))
            SettingsGroup {
                ThemeModeCard(theme = state.appTheme, onSelect = onSelectAppTheme)
                SettingsGroupDivider(inset = false)
                SettingsMenuRow(
                    icon = LucideR.drawable.lucide_ic_languages,
                    title = stringResource(R.string.settings_language),
                    trailing = stringResource(state.appLanguage.titleRes()),
                    tone = MenuTone.Blue,
                    onClick = onOpenLanguage,
                )
                SettingsGroupDivider()
                SettingsMenuRow(
                    icon = LucideR.drawable.lucide_ic_panel_bottom,
                    title = stringResource(R.string.settings_navigation_style),
                    trailing = stringResource(state.navigationStyle.titleRes()),
                    tone = MenuTone.Violet,
                    onClick = onOpenNavigation,
                )
            }

            SettingsSectionLabel(stringResource(R.string.settings_section_app))
            SettingsGroup {
                SettingsMenuRow(
                    icon = LucideR.drawable.lucide_ic_layers,
                    title = stringResource(R.string.context_settings),
                    tone = MenuTone.Teal,
                    onClick = onOpenContext,
                )
                SettingsGroupDivider()
                SettingsMenuRow(
                    icon = LucideR.drawable.lucide_ic_terminal,
                    title = stringResource(R.string.linux_title),
                    tone = MenuTone.Blue,
                    onClick = onOpenLinux,
                )
                SettingsGroupDivider()
                SettingsMenuRow(
                    icon = LucideR.drawable.lucide_ic_monitor_play,
                    title = stringResource(R.string.settings_preview),
                    tone = MenuTone.Violet,
                    onClick = onOpenPreview,
                )
                SettingsGroupDivider()
                SettingsMenuRow(
                    icon = LucideR.drawable.lucide_ic_refresh_cw,
                    title = stringResource(R.string.settings_update),
                    trailing = state.currentVersion.ifBlank { "—" },
                    tone = MenuTone.Teal,
                    onClick = onOpenUpdate,
                )
                SettingsGroupDivider()
                SettingsMenuRow(
                    icon = LucideR.drawable.lucide_ic_info,
                    title = stringResource(R.string.settings_about),
                    tone = MenuTone.Blue,
                    onClick = onOpenAbout,
                )
            }

            SettingsSectionLabel(stringResource(R.string.settings_section_diagnostics))
            SettingsGroup {
                SettingsMenuRow(
                    icon = LucideR.drawable.lucide_ic_triangle_alert,
                    title = stringResource(R.string.settings_crash_logs),
                    trailing = if (state.crashReports.isEmpty()) {
                        stringResource(R.string.settings_crash_logs_empty)
                    } else {
                        stringResource(R.string.settings_crash_logs_count, state.crashReports.size)
                    },
                    tone = MenuTone.Amber,
                    onClick = onOpenCrashLog,
                )
                SettingsGroupDivider()
                SettingsMenuRow(
                    icon = LucideR.drawable.lucide_ic_scroll_text,
                    title = stringResource(R.string.settings_app_logs),
                    trailing = if (state.appLogFiles.isEmpty()) {
                        stringResource(R.string.settings_app_logs_empty)
                    } else {
                        stringResource(R.string.settings_app_logs_count, state.appLogFiles.size)
                    },
                    tone = MenuTone.Teal,
                    onClick = onOpenAppLogs,
                )
            }
        }
    }
}

/** 固定标题给悬浮返回键留出空间，滚动内容避开系统导航栏。 */
@Composable
internal fun SettingsMenuLayout(title: String, content: @Composable ColumnScope.() -> Unit) {
    Box(Modifier.fillMaxSize().navigationBarsPadding(), contentAlignment = Alignment.TopCenter) {
        Column(Modifier.widthIn(max = 640.dp).fillMaxSize()) {
            Box(
                Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = 20.dp, end = 76.dp),
                contentAlignment = Alignment.CenterStart,
            ) {
                Text(
                    title,
                    modifier = Modifier.semantics { heading() },
                    color = MaterialTheme.colorScheme.onSurface,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 26.sp,
                    lineHeight = 34.sp,
                )
            }
            content()
        }
    }
}

@Composable
internal fun SettingsSectionLabel(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.68f),
        modifier = Modifier.padding(start = 6.dp, top = 20.dp, bottom = 8.dp).semantics { heading() },
    )
}

@Composable
internal fun SettingsGroup(content: @Composable ColumnScope.() -> Unit) {
    Surface(
        shape = SettingsCardShape,
        color = MaterialTheme.colorScheme.surface,
        border = BorderStroke(CardBorderWidth, MaterialTheme.colorScheme.outlineVariant),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(content = content)
    }
}

@Composable
internal fun SettingsGroupDivider(inset: Boolean = true) {
    HorizontalDivider(
        modifier = Modifier.padding(start = if (inset) 62.dp else 16.dp, end = 16.dp),
        thickness = 0.5.dp,
        color = MaterialTheme.colorScheme.outlineVariant,
    )
}

@Composable
private fun ModelServiceEntry(model: String, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(SettingsCardShape)
            .background(Brush.horizontalGradient(listOf(colors.primaryContainer, colors.surface)))
            .border(CardBorderWidth, colors.primary.copy(alpha = 0.17f), SettingsCardShape)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(16.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        ModelServiceMark(Modifier.size(48.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(
                stringResource(R.string.settings_model_provider),
                color = colors.onSurface,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                if (model.isBlank()) stringResource(R.string.settings_model_not_configured)
                else stringResource(R.string.settings_model_current, model),
                style = MaterialTheme.typography.bodyMedium,
                color = colors.onSurface.copy(alpha = 0.68f),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        MenuChevron()
    }
}

/** 设置首页入口与空列表共用的三层模型图标。 */
@Composable
internal fun ModelServiceMark(modifier: Modifier) {
    val primary = MaterialTheme.colorScheme.primary
    Canvas(modifier) {
        val unit = size.minDimension
        for (layer in 2 downTo 0) {
            val y = unit * (0.31f + layer * 0.19f)
            val plate = Path().apply {
                moveTo(unit * 0.5f, y - unit * 0.22f)
                lineTo(unit * 0.94f, y)
                lineTo(unit * 0.5f, y + unit * 0.22f)
                lineTo(unit * 0.06f, y)
                close()
            }
            val color = primary.copy(alpha = 1f - layer * 0.27f)
            drawPath(plate, color)
            drawPath(plate, color, style = Stroke(width = unit * 0.06f, join = StrokeJoin.Round))
        }
    }
}

/** 三张预览的展示顺序：默认的「跟随系统」在左，然后深色，最后浅色。 */
private val ThemeOptions = listOf(AppTheme.SYSTEM, AppTheme.DARK, AppTheme.LIGHT)

@Composable
private fun ThemeModeCard(
    theme: AppTheme,
    onSelect: (AppTheme) -> Unit,
) {
    val systemDark = isSystemInDarkTheme()
    val currentDark = theme.isDark(systemDark)
    val label = stringResource(R.string.settings_color_mode)
    Row(
        modifier = Modifier.fillMaxWidth().padding(12.dp)
            .selectableGroup().semantics { contentDescription = label },
        horizontalArrangement = Arrangement.spacedBy(8.dp),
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
            .selectable(selected = selected, role = Role.RadioButton) {
                if (selected) return@selectable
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
                .widthIn(max = 152.dp)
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
            if (selected) {
                Icon(
                    imageVector = Icons.Filled.Check,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onPrimary,
                    modifier = Modifier.align(Alignment.TopStart).padding(5.dp)
                        .background(MaterialTheme.colorScheme.primary, CircleShape).size(16.dp).padding(2.dp),
                )
            }
        }
        Text(
            text = stringResource(theme.titleRes()),
            fontSize = 13.sp,
            lineHeight = 18.sp,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
            color = if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface.copy(alpha = 0.72f),
            textAlign = TextAlign.Center,
            modifier = Modifier.padding(top = 6.dp),
        )
    }
}

/** 跟随系统时在同一张聊天预览上各画一半，三种模式的布局始终相同。 */
@Composable
private fun ThemePreview(theme: AppTheme, modifier: Modifier) {
    Canvas(modifier) {
        drawMiniChat(dark = theme == AppTheme.DARK)
        if (theme == AppTheme.SYSTEM) {
            val split = Path().apply {
                moveTo(size.width, 0f)
                lineTo(size.width, size.height)
                lineTo(0f, size.height)
                close()
            }
            clipPath(split) { drawMiniChat(dark = true) }
        }
    }
}

private fun DrawScope.drawMiniChat(dark: Boolean) {
    val surface = if (dark) Color(0xFF1B1D2D) else Color(0xFFF0F2F9)
    val accent = if (dark) Color(0xFFA5B4FC) else Color(0xFF4F46E5)
    val ink = if (dark) Color(0xFF8C90A6) else Color(0xFFA0A6B9)
    val w = size.width
    val h = size.height
    fun pill(left: Float, top: Float, width: Float, height: Float, color: Color) {
        val radius = h * height / 2f
        drawRoundRect(color, Offset(left * w, top * h), Size(width * w, height * h), CornerRadius(radius))
    }
    drawRect(surface)
    pill(0.49f, 0.13f, 0.42f, 0.19f, accent.copy(alpha = 0.8f))
    pill(0.10f, 0.42f, 0.59f, 0.065f, ink)
    pill(0.10f, 0.55f, 0.36f, 0.065f, ink)
    pill(0.08f, 0.73f, 0.84f, 0.18f, if (dark) Color(0xFF36394D) else Color.White)
    drawCircle(accent, h * 0.059f, Offset(w * 0.85f, h * 0.82f))
}

private const val PreviewAspectRatio = 1.58f
private val PreviewRingWidth = 2.dp
private val PreviewRingGap = 4.dp
private val PreviewShape = RoundedCornerShape(10.dp)
private val PreviewRingShape = RoundedCornerShape(14.dp)

private enum class MenuTone(val light: Color, val dark: Color) {
    Blue(Color(0xFF2361BD), Color(0xFF8CBBFF)),
    Violet(Color(0xFF6346C5), Color(0xFFBCA6FF)),
    Teal(Color(0xFF087969), Color(0xFF71D8C1)),
    Amber(Color(0xFFAE590A), Color(0xFFFFBB75)),
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SettingsMenuRow(
    @DrawableRes icon: Int,
    title: String,
    tone: MenuTone,
    onClick: () -> Unit,
    trailing: String? = null,
) {
    val colors = MaterialTheme.colorScheme
    val tint = if (colors.surface.luminance() < 0.5f) tone.dark else tone.light
    Row(
        modifier = Modifier.fillMaxWidth()
            .clickable(role = Role.Button, onClick = onClick)
            .heightIn(min = 56.dp)
            .padding(horizontal = 16.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Icon(
            painterResource(icon),
            contentDescription = null,
            tint = tint,
            modifier = Modifier.size(34.dp)
                .background(tint.copy(alpha = 0.11f), RoundedCornerShape(11.dp)).padding(7.dp),
        )
        FlowRow(
            modifier = Modifier.weight(1f),
            horizontalArrangement = Arrangement.SpaceBetween,
            itemVerticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                title,
                color = colors.onSurface,
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.padding(end = 8.dp),
            )
            if (trailing != null) {
                Text(
                    trailing,
                    color = colors.onSurface.copy(alpha = 0.65f),
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
        }
        MenuChevron()
    }
}

@Composable
private fun MenuChevron() {
    Icon(
        imageVector = Icons.AutoMirrored.Filled.KeyboardArrowRight,
        contentDescription = null,
        tint = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.size(18.dp),
    )
}

@Composable
private fun LanguagePage(language: AppLanguage, onSelect: (AppLanguage) -> Unit) {
    SettingsOptions(stringResource(R.string.settings_language)) {
        AppLanguage.entries.forEachIndexed { index, option ->
            if (index > 0) SettingsGroupDivider(inset = false)
            SettingsOptionRow(
                title = stringResource(option.titleRes()),
                description = stringResource(option.descRes()),
                selected = option == language,
                onClick = { onSelect(option) },
            )
        }
    }
}

@Composable
private fun NavigationStylePage(style: NavigationStyle, onSelect: (NavigationStyle) -> Unit) {
    SettingsOptions(stringResource(R.string.settings_navigation_style)) {
        NavigationStyle.entries.forEachIndexed { index, option ->
            if (index > 0) SettingsGroupDivider(inset = false)
            SettingsOptionRow(
                title = stringResource(option.titleRes()),
                description = stringResource(option.descRes()),
                selected = option == style,
                onClick = { onSelect(option) },
            )
        }
    }
}

@Composable
private fun SettingsOptions(title: String, options: @Composable ColumnScope.() -> Unit) {
    SettingsMenuLayout(title) {
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(SettingsListPadding),
        ) {
            SettingsGroup { Column(Modifier.selectableGroup(), content = options) }
        }
    }
}

@Composable
private fun SettingsOptionRow(
    title: String,
    description: String,
    selected: Boolean,
    onClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    Row(
        modifier = Modifier.fillMaxWidth()
            .selectable(selected = selected, role = Role.RadioButton, onClick = onClick)
            .padding(16.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(
                text = title,
                style = MaterialTheme.typography.titleMedium,
                color = if (selected) colors.primary else colors.onSurface,
            )
            Text(
                text = description,
                style = MaterialTheme.typography.bodyMedium,
                color = colors.onSurface.copy(alpha = 0.66f),
            )
        }
        if (selected) {
            Icon(
                imageVector = Icons.Filled.Check,
                contentDescription = null,
                tint = colors.onPrimary,
                modifier = Modifier.size(22.dp).background(colors.primary, CircleShape).padding(3.dp),
            )
        } else {
            Box(Modifier.size(22.dp).border(1.5.dp, colors.onSurfaceVariant.copy(alpha = 0.6f), CircleShape))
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
