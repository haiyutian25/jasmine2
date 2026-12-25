package com.jasmine.core.designsystem.floating.nav

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * 展开后的导航条样式。悬浮行为、展开方式与拖拽吸附对两种样式完全一致，
 * 这里只决定选中态怎么画。
 */
enum class FloatingNavBarStyle {
    /** 圆形指示器弹簧式移动到选中项。 */
    SPRING,

    /** 液体凸起沿导航条拉伸到选中项。 */
    LIQUID,
}

/**
 * 底部悬浮导航的样式配置，所有字段都有默认值，可逐项覆盖。
 *
 * 颜色为 `null` 时回落到主题色，因此组件不写死任何调色板：
 * 白色主题取 `surfaceContainerLowest`，深色主题取 `secondaryContainer`，
 * 与顶部悬浮栏取色的规则一致。
 */
@Immutable
data class FloatingNavStyle(
    /** 展开后的导航条样式。 */
    val barStyle: FloatingNavBarStyle = FloatingNavBarStyle.SPRING,
    /** 导航条与折叠圆的背景色；`null` 时按主题明暗自动选择。 */
    val barColor: Color? = null,
    /** 未选中图标与文字的颜色。 */
    val contentColor: Color? = null,
    /** 选中态指示器／凸起的颜色。 */
    val accentColor: Color? = null,
    /** 选中态图标与文字的颜色。 */
    val onAccentColor: Color? = null,
    /** 折叠圆与胶囊的描边色。 */
    val outlineColor: Color? = null,
    /** 折叠时圆的直径。 */
    val collapsedSize: Dp = 54.dp,
    /** 折叠圆的图标尺寸。 */
    val collapsedIconSize: Dp = 20.dp,
    /** 折叠圆的文字尺寸。 */
    val collapsedLabelSize: TextUnit = 10.sp,
    /** 距屏幕左右／底部边缘的安全间距。 */
    val edgeMargin: Dp = 16.dp,
    /** 未移动时距底边的高度，正好落在单手握持的拇指区。 */
    val startRise: Dp = 225.dp,
    /** 最多能拖到多高，用来避让顶部悬浮栏。 */
    val topLimit: Dp = 110.dp,
    /** 静置透明度：压在页面上时不挡住内容。 */
    val restingAlpha: Float = 0.55f,
    /** 按住或拖动时的透明度。 */
    val pressedAlpha: Float = 1f,
    /** 手指位移小于该值且没有移动过，才算一次点击而不是拖拽。 */
    val tapSlop: Dp = 8.dp,
    /** 展开动画时长。 */
    val expandMillis: Int = 220,
    /** 收起动画时长。 */
    val foldMillis: Int = 180,
    /** 折叠圆淡入时长。 */
    val buttonMillis: Int = 240,
    /** 透明度变化时长。 */
    val alphaMillis: Int = 160,
    /** 是否自动避让系统导航栏 / 手势条 Insets。 */
    val applyNavigationBarInsets: Boolean = true,
)

/**
 * 组件内部使用的、已解析过主题的样式快照。
 *
 * 只在组合期解析一次，之后逐层传下去，避免每个子组件各自去读 `MaterialTheme`，
 * 也避免同一个颜色在两处算出不同结果。
 */
@Immutable
internal data class NavSpec(
    val barStyle: FloatingNavBarStyle,
    val barColor: Color,
    val content: Color,
    val accent: Color,
    val onAccent: Color,
    val outline: Color,
    val collapsedSize: Dp,
    val iconSize: Dp,
    val labelSize: TextUnit,
    val edge: Dp,
    val startRise: Dp,
    val topLimit: Dp,
    val restingAlpha: Float,
    val pressedAlpha: Float,
    val tapSlop: Dp,
    val expandMillis: Int,
    val foldMillis: Int,
    val buttonMillis: Int,
    val alphaMillis: Int,
    val applyNavigationBarInsets: Boolean,
)

/** 浅色底用最低容器色 + onSurface，深色底用 secondary 容器，与顶部悬浮栏同一套规则。 */
private const val LIGHT_SURFACE_LUMINANCE = 0.5f

@Composable
internal fun FloatingNavStyle.resolve(): NavSpec {
    val colorScheme = MaterialTheme.colorScheme
    val isLight = colorScheme.surface.luminance() > LIGHT_SURFACE_LUMINANCE
    return NavSpec(
        barStyle = barStyle,
        barColor = barColor
            ?: if (isLight) colorScheme.surfaceContainerLowest else colorScheme.secondaryContainer,
        content = contentColor
            ?: if (isLight) colorScheme.onSurface else colorScheme.onSecondaryContainer,
        accent = accentColor ?: colorScheme.primary,
        onAccent = onAccentColor ?: colorScheme.onPrimary,
        outline = outlineColor ?: colorScheme.outlineVariant,
        collapsedSize = collapsedSize,
        iconSize = collapsedIconSize,
        labelSize = collapsedLabelSize,
        edge = edgeMargin,
        startRise = startRise,
        topLimit = topLimit,
        restingAlpha = restingAlpha,
        pressedAlpha = pressedAlpha,
        tapSlop = tapSlop,
        expandMillis = expandMillis,
        foldMillis = foldMillis,
        buttonMillis = buttonMillis,
        alphaMillis = alphaMillis,
        applyNavigationBarInsets = applyNavigationBarInsets,
    )
}
