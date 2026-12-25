package com.jasmine.core.designsystem.floating

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * FloatingTopBar 的样式配置。所有字段都有合理默认值，可逐项覆盖。
 */
@Immutable
data class FloatingTopBarStyle(
    /** 悬浮容器背景色；支持透明度。 */
    val containerColor: Color = Color.White.copy(alpha = 0.94f),
    /** 图标与默认内容颜色。 */
    val contentColor: Color = Color(0xFF121212),
    /** 胶囊容器高度；单按钮时为圆形直径。 */
    val containerHeight: Dp = 44.dp,
    /** 容器圆角；胶囊形态默认 50% 由组件内部处理。 */
    val cornerRadius: Dp = 22.dp,
    /** 容器内边距，决定按钮与容器边缘的间距。 */
    val containerPadding: PaddingValues = PaddingValues(5.dp),
    /** 单个操作按钮尺寸。 */
    val buttonSize: Dp = 34.dp,
    /** 按钮间距。 */
    val buttonSpacing: Dp = 4.dp,
    /** 图标尺寸。 */
    val iconSize: Dp = 18.dp,
    /** 容器阴影，越小越贴近 ChatGPT 的轻量风格。 */
    val elevation: Dp = 8.dp,
    /** 背景模糊半径；大于 0 时在容器下方渲染模糊层（Android 12+ 生效）。 */
    val blurRadius: Dp = 0.dp,
    /** 距屏幕左右边缘的间距。 */
    val horizontalMargin: Dp = 14.dp,
    /** 距安全区顶部的间距。 */
    val topMargin: Dp = 6.dp,
    /** 是否自动应用状态栏/刘海安全区 Insets。 */
    val safeAreaInsetPadding: Boolean = true,
    /** 显隐、按下缩放等动画时长与曲线。 */
    val animationSpec: FiniteAnimationSpec<Float> = tween(
        durationMillis = 220,
        easing = FastOutSlowInEasing,
    ),
    /** 禁用态透明度。 */
    val disabledAlpha: Float = 0.38f,
)
