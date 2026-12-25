package com.jasmine.core.designsystem.floating

import androidx.compose.foundation.layout.BoxScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector

/**
 * 悬浮操作栏中的一个操作项。组件只负责渲染与分发点击，业务语义由调用方持有。
 *
 * [icon] 与 [customContent] 二选一：前者用于标准图标按钮，后者用于完全自定义的按钮内容。
 */
@Immutable
data class FloatingActionItem(
    val id: String,
    val onClick: () -> Unit,
    val contentDescription: String? = null,
    val icon: ImageVector? = null,
    val customContent: (@Composable BoxScope.() -> Unit)? = null,
    val enabled: Boolean = true,
    val badge: FloatingActionBadge? = null,
    /** 覆盖默认图标颜色；null 时使用样式中的 contentColor。 */
    val tint: Color? = null,
)

/** 按钮角标：仅有 [color] 时显示圆点，提供 [text] 时显示文字角标。 */
@Immutable
data class FloatingActionBadge(
    val color: Color = Color(0xFFE5484D),
    val text: String? = null,
)
