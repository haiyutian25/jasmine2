package com.jasmine.core.designsystem.floating

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.BlurredEdgeTreatment
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * 独立悬浮的顶部操作栏：不占页面流布局、不依赖 Scaffold/Navigation、不做业务跳转。
 *
 * 使用方式：把组件放进 `Box`，用 `Modifier.align(...)` 决定位置，页面内容在其下方正常滚动：
 * ```
 * Box(Modifier.fillMaxSize()) {
 *     ChatContent()
 *     FloatingTopBar(
 *         items = listOf(newChat, settings),
 *         modifier = Modifier.align(Alignment.TopCenter),
 *     )
 * }
 * ```
 *
 * 单个操作项渲染为圆形按钮，多个操作项组合为胶囊容器；安全区 Insets 由组件内部处理。
 */
@Composable
fun FloatingTopBar(
    items: List<FloatingActionItem>,
    modifier: Modifier = Modifier,
    style: FloatingTopBarStyle = FloatingTopBarStyle(),
    state: FloatingTopBarState = rememberFloatingTopBarState(),
    content: (@Composable RowScope.() -> Unit)? = null,
) {
    AnimatedVisibility(
        visible = state.visible && (content != null || items.isNotEmpty()),
        enter = fadeIn(style.animationSpec) +
            scaleIn(initialScale = 0.92f, animationSpec = style.animationSpec),
        exit = fadeOut(style.animationSpec) +
            scaleOut(targetScale = 0.92f, animationSpec = style.animationSpec),
        modifier = modifier,
    ) {
        val isSingle = content == null && items.size == 1
        val shape = if (isSingle) CircleShape else RoundedCornerShape(style.cornerRadius)

        Box(
            modifier = Modifier
                .then(
                    if (style.safeAreaInsetPadding) {
                        Modifier.windowInsetsPadding(
                            WindowInsets.statusBars.only(
                                WindowInsetsSides.Top + WindowInsetsSides.Horizontal,
                            ),
                        )
                    } else {
                        Modifier
                    },
                )
                .padding(
                    start = style.horizontalMargin,
                    end = style.horizontalMargin,
                    top = style.topMargin,
                ),
        ) {
            if (style.blurRadius > 0.dp) {
                Box(
                    Modifier
                        .matchParentSize()
                        .blur(style.blurRadius, edgeTreatment = BlurredEdgeTreatment.Unbounded)
                        .background(style.containerColor, shape),
                )
            }

            Surface(
                shape = shape,
                color = if (style.blurRadius > 0.dp) Color.Transparent else style.containerColor,
                shadowElevation = if (style.blurRadius > 0.dp) 0.dp else style.elevation,
                modifier = Modifier.height(style.containerHeight),
            ) {
                Row(
                    modifier = Modifier.fillMaxHeight().padding(style.containerPadding),
                    horizontalArrangement = Arrangement.spacedBy(style.buttonSpacing),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (content != null) {
                        content()
                    } else {
                        items.forEach { item ->
                            FloatingActionButton(item = item, style = style)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun FloatingActionButton(
    item: FloatingActionItem,
    style: FloatingTopBarStyle,
) {
    val interactionSource = remember(item.id) { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed && item.enabled) 0.9f else 1f,
        animationSpec = style.animationSpec,
        label = "floatingActionScale",
    )
    val descriptionModifier = if (item.contentDescription != null) {
        Modifier.semantics { contentDescription = item.contentDescription }
    } else {
        Modifier
    }

    Box(
        modifier = Modifier
            .size(style.buttonSize)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(CircleShape)
            .clickable(
                interactionSource = interactionSource,
                indication = ripple(bounded = false),
                enabled = item.enabled,
                role = Role.Button,
                onClick = item.onClick,
            )
            .then(descriptionModifier),
        contentAlignment = Alignment.Center,
    ) {
        val contentAlpha = if (item.enabled) 1f else style.disabledAlpha
        val customContent = item.customContent
        when {
            customContent != null -> Box(Modifier.alpha(contentAlpha)) { customContent() }
            item.icon != null -> Icon(
                imageVector = item.icon,
                contentDescription = null,
                tint = (item.tint ?: style.contentColor).copy(alpha = contentAlpha),
                modifier = Modifier.size(style.iconSize),
            )
        }
        item.badge?.let { badge ->
            Badge(badge)
        }
    }
}

@Composable
private fun BoxScope.Badge(badge: FloatingActionBadge) {
    Box(
        modifier = Modifier
            .align(Alignment.TopEnd)
            .offset(x = 3.dp, y = (-3).dp)
            .clip(CircleShape)
            .background(badge.color)
            .padding(horizontal = if (badge.text == null) 0.dp else 4.dp, vertical = 1.dp),
        contentAlignment = Alignment.Center,
    ) {
        if (badge.text != null) {
            Text(text = badge.text, color = Color.White, fontSize = 9.sp)
        } else {
            Box(Modifier.size(8.dp))
        }
    }
}
