package com.jasmine.core.designsystem.floating.nav

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerId
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp

/**
 * 图标和文字一起上移一点，让「图标 + 文字」整体居中，而不是只有图标居中。
 */
private val CollapsedContentLift: Dp = 3.dp

/**
 * 展开条上方保留的透明空间：展开／收起的横向裁剪会切掉内容，
 * 液体样式的凸起会画到条子顶边之上，没有这段留白就会在展开途中被切掉。
 */
private val BarHeadroom: Dp = 20.dp

/**
 * 展开条下方保留的透明空间：同样为了不让裁剪切掉描边。条子会向上移这么多，
 * 所以高度始终与折叠圆相同，展开和收起时不会跳动。
 */
private val BarEdgeRoom: Dp = 2.dp

/** 折叠圆与胶囊的描边宽度，和顶部悬浮栏保持一致。 */
private val CollapsedBorderWidth: Dp = 1.dp

/**
 * 悬浮导航：一个圆钮，点开变成整条导航，可拖动、松手吸附到左右边缘。
 *
 * 悬浮件只画 [state]、通过 [onAction] 上报手指做了什么，自己不留任何状态：
 * 是否展开、停在哪儿、一次手势算点击还是拖拽都由外部决定，所以同一次手指动作
 * 永远得到同样的结果，读状态也只有一个地方。
 *
 * 折叠态不是实心主色圆，而是和顶部悬浮按钮同一种面板：底色 + 细描边 + 该面板的内容色，
 * 因为它只表示「当前在哪个页面」，不是一次选择。
 *
 * 展开条在原地收起：宽度向自己的中线收拢、同时淡出，全部收完圆钮才淡入，别的都不动，
 * 所以读起来是一次动作，而不是「第二次展开」。
 *
 * @param tabs 目标页，按绘制顺序给出。
 * @param selectedIndex 当前页在 [tabs] 中的下标。
 * @param label 目标页的文字。
 * @param icon 目标页的图标。
 * @param state 悬浮导航的状态：是否展开、停在哪儿。
 * @param style 样式；默认给主题色与 54dp 圆钮。
 * @param onSelect 用户选中某一页时回调。
 * @param onAction 悬浮件上报的所有手势与布局变化。
 * @param modifier 组件占用的槽位；应在页面之上 `fillMaxSize` 以形成 Overlay。
 */
@Composable
fun <T> FloatingNav(
    tabs: List<T>,
    selectedIndex: Int,
    label: @Composable (T) -> String,
    icon: @Composable (T) -> NavIcon,
    state: FloatingNavState,
    style: FloatingNavStyle,
    onSelect: (Int) -> Unit,
    onAction: (FloatingNavAction) -> Unit,
    modifier: Modifier = Modifier,
) {
    val spec = style.resolve()
    val density = LocalDensity.current
    // 只避让系统导航栏／手势条，不避让输入法：键盘弹起时导航应该被键盘盖住，而不是浮到键盘上。
    val bottomInset = if (spec.applyNavigationBarInsets) {
        WindowInsets.navigationBars.getBottom(density)
    } else {
        0
    }
    val measureSlot = rememberFloatingNavMetrics(spec, bottomInset)
    val placement = with(density) {
        DpOffset(
            x = -(spec.edge + state.restingInsetPx.toDp()),
            y = -(state.shownRisePx.toDp() + spec.edge + bottomInset.toDp()),
        )
    }

    Box(
        modifier = modifier.onSizeChanged { bounds ->
            measureSlot(bounds)?.let(onAction)
        },
    ) {
        // 先画接住「条外点击」的透明层，让条子和圆钮压在它上面：
        // 点目标是落在目标上的，其它位置落在这一层上并收起。不能最后画，否则会吞掉目标的点击。
        if (state.expanded) {
            Scrim(onClick = { onAction(FloatingNavAction.FoldBack) })
        }

        // 两种状态站在同一高度，展开／收起只改变宽度和圆角，高度不变。
        ExpandedBar(
            expanded = state.expanded,
            rise = placement.y,
            spec = spec,
            onTouch = { onAction(FloatingNavAction.Interaction) },
        ) {
            BarContent(
                tabs = tabs,
                selectedIndex = selectedIndex,
                label = label,
                icon = icon,
                onSelect = onSelect,
                spec = spec,
            )
        }

        // 圆钮只淡入：收起动画结束时它才出现，再放大一次会读成「又一次展开」。
        // 距边缘的留白已经包含在 offset 里，这里不再加 padding。
        AnimatedVisibility(
            visible = !state.expanded,
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .offset(x = placement.x, y = placement.y),
            enter = fadeIn(animationSpec = tween(durationMillis = spec.buttonMillis)),
            exit = fadeOut(animationSpec = tween(durationMillis = 0)),
        ) {
            CollapsedButton(
                icon = icon(tabs[selectedIndex]),
                label = label(tabs[selectedIndex]),
                spec = spec,
                dragging = state.dragging,
                onAction = onAction,
            )
        }
    }
}

/**
 * 从槽位量出悬浮件的活动空间。
 *
 * 槽位要在第一遍布局之后才有大小，而用 0 尺寸算出来的区间是反向的——这正是这套组件
 * 第一次布局就崩掉的原因。所以在拿到有效槽位之前什么都不上报，状态保持自己的默认值。
 *
 * @return 测量槽位并返回要上报的动作；槽位还没有尺寸时返回 null。
 */
@Composable
private fun rememberFloatingNavMetrics(
    spec: NavSpec,
    bottomInsetPx: Int,
): (IntSize) -> FloatingNavAction? {
    val density = LocalDensity.current
    return remember(spec, bottomInsetPx, density) {
        val piece = with(density) { spec.collapsedSize.toPx() }
        val edge = with(density) { spec.edge.toPx() }
        val topLimit = with(density) { spec.topLimit.toPx() }
        val startY = with(density) { spec.startRise.toPx() }
        val tapSlop = with(density) { spec.tapSlop.toPx() }
        val inset = bottomInsetPx.toFloat()
        val measure: (IntSize) -> FloatingNavAction? = { bounds: IntSize ->
            if (bounds.width > 0 && bounds.height > 0) {
                FloatingNavAction.MetricsChanged(
                    FloatingNavMetrics(
                        edgePx = edge,
                        startRisePx = startY,
                        maxInsetPx = (bounds.width.toFloat() - piece - edge * 2f)
                            .coerceAtLeast(0f),
                        maxRisePx = (bounds.height.toFloat() - topLimit - piece - edge - inset)
                            .coerceAtLeast(startY),
                        tapSlopPx = tapSlop,
                        measured = true,
                    ),
                )
            } else {
                null
            }
        }
        measure
    }
}

/**
 * 展开的导航条：从屏幕中线向两侧展开，收起时在同一处把宽度收回去，别的都不动。
 */
@Composable
private fun BoxScope.ExpandedBar(
    expanded: Boolean,
    rise: Dp,
    spec: NavSpec,
    onTouch: () -> Unit,
    content: @Composable () -> Unit,
) {
    AnimatedVisibility(
        visible = expanded,
        modifier = Modifier
            .align(Alignment.BottomCenter)
            // 下面多留的空间在这里还回去，条子本身的高度不变，收起时不会跳。
            .offset(y = rise + BarEdgeRoom)
            .fillMaxWidth(),
        enter = expandHorizontally(expandFrom = Alignment.CenterHorizontally) +
            fadeIn(animationSpec = tween(durationMillis = spec.expandMillis)),
        exit = shrinkHorizontally(shrinkTowards = Alignment.CenterHorizontally) +
            fadeOut(animationSpec = tween(durationMillis = spec.foldMillis)),
    ) {
        // 监听层只包住条子，不包住它居中的整行：包整行会在整个屏幕铺一张触摸目标，
        // 本来点到旁边页面的手指会被它接走，而不是去收起导航。
        //
        // 上方留白是透明的、条子贴着它的底边，所以条子保持自己的高度。留白是为了
        // 展开／收起的裁剪，液体样式的凸起画在条子上方，没有留白会在动画途中被切掉。
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = BarHeadroom, bottom = BarEdgeRoom),
            contentAlignment = Alignment.BottomCenter,
        ) {
            TouchAware(onTouch = onTouch, content = content)
        }
    }
}

/**
 * 真正的导航条，按 [NavSpec.barStyle] 选择展开样式，居中放在给定宽度里。
 */
@Composable
private fun <T> BarContent(
    tabs: List<T>,
    selectedIndex: Int,
    label: @Composable (T) -> String,
    icon: @Composable (T) -> NavIcon,
    onSelect: (Int) -> Unit,
    spec: NavSpec,
) {
    Box(
        modifier = Modifier.fillMaxWidth(),
        contentAlignment = Alignment.Center,
    ) {
        when (spec.barStyle) {
            FloatingNavBarStyle.SPRING -> SpringCapsuleBar(
                tabs = tabs,
                selectedIndex = selectedIndex,
                label = label,
                icon = icon,
                onSelect = onSelect,
                spec = spec,
            )

            FloatingNavBarStyle.LIQUID -> LiquidBumpBar(
                tabs = tabs,
                selectedIndex = selectedIndex,
                label = label,
                icon = icon,
                onSelect = onSelect,
                spec = spec,
            )
        }
    }
}

/**
 * 折叠态的圆钮：当前页的图标与文字，别的不画。
 *
 * 平时半透明，让背后的页面还能读；只有被按住或拖动时才完全浮现，
 * 因为那时用户正看着它。
 */
@Composable
private fun CollapsedButton(
    icon: NavIcon,
    label: String,
    spec: NavSpec,
    dragging: Boolean,
    onAction: (FloatingNavAction) -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()

    // 手势协程只启动一次、不会重启，所以不能读它创建时捕获的回调：
    // 那样一直是首帧的实例，导致每次拖动都从起点重新算、松手又弹回去。
    // 用 rememberUpdatedState 让同一个协程始终调到最新的回调。
    val currentOnAction by rememberUpdatedState(onAction)

    // 静置半透明、按住变实：只是在页面上的时候让页面透出来，要动它的时候再浮现。
    val alpha by animateFloatAsState(
        targetValue = if (dragging || pressed) spec.pressedAlpha else spec.restingAlpha,
        animationSpec = tween(durationMillis = spec.alphaMillis),
        label = "collapsedAlpha",
    )

    Box(
        modifier = Modifier
            .size(spec.collapsedSize)
            .graphicsLayer { this.alpha = alpha }
            .clip(shape = CircleShape)
            .background(color = spec.barColor, shape = CircleShape)
            .border(
                border = BorderStroke(width = CollapsedBorderWidth, color = spec.outline),
                shape = CircleShape,
            )
            // 一个手势同时完成两件事，而且必须是一个：两个 detector 挂在同一节点上会抢同一次触摸，
            // 手指一动 tap 识别器就接管并取消拖拽，结果只能「挪一下」。
            // 手动等指针可以一直跟到抬起；完全没移动过的松手按 0 距离上报，
            // 外部据此判定为点击、展开导航条。
            .pointerInput(Unit) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    // 两个都要：标志位说明有没有移动过，距离说明手指最后是否回到起点。
                    // 「移动出去又回到起点」不算点击，哪怕最终距离是 0。
                    var moved = false
                    val travelled = dragUntilUp(down.id, down.position) { delta ->
                        moved = true
                        currentOnAction(FloatingNavAction.Dragged(delta.x, delta.y))
                    }
                    currentOnAction(
                        FloatingNavAction.Released(moved = moved, travelledPx = travelled),
                    )
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        ButtonContent(
            icon = icon,
            label = label,
            spec = spec,
            pressed = pressed,
        )
    }
}

/**
 * 跟随一根手指直到抬起，把每次移动交给 [onMove]，并返回手指最终离按下点的距离。
 *
 * 距离按「按下点 → 松手点」计算而不是一路累加：手指晃出去又回来仍然算点击，
 * 最后一次跳着抬起也仍然算拖拽。
 *
 * 一直跟到抬起，而不是在第一个看起来像拖动的事件处结束：还没移动过的指针
 * 上报不出可拖的距离，把它当成手势结束，会让一次拖拽松手被读成点击、又展开导航。
 *
 * @param pointerId 要跟随的手指，即最先按下的那根。
 * @param origin 按下点。
 * @param onMove 每次移动的距离。
 */
private suspend fun AwaitPointerEventScope.dragUntilUp(
    pointerId: PointerId,
    origin: Offset,
    onMove: (Offset) -> Unit,
): Float {
    var last = origin
    var pressed = true
    while (pressed) {
        val change = awaitPointerEvent().changes.firstOrNull { it.id == pointerId }
        pressed = change != null && change.pressed
        if (change != null) {
            val delta = change.position - change.previousPosition
            if (delta.getDistance() > 0f) {
                change.consume()
                onMove(delta)
            }
            last = change.position
        }
    }
    return (last - origin).getDistance()
}

/**
 * 圆钮里的内容：当前页的图标，下面一行文字。
 *
 * 图标整笔绘制、不带「刚选中」的描边动画，因为圆钮只表示当前在哪一页，不是一次选择。
 */
@Composable
private fun ButtonContent(
    icon: NavIcon,
    label: String,
    spec: NavSpec,
    pressed: Boolean,
) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
        modifier = Modifier.offset(y = -CollapsedContentLift),
    ) {
        TracingNavIcon(
            icon = icon,
            tint = spec.content,
            selected = false,
            pressed = pressed,
            modifier = Modifier.size(spec.iconSize),
        )
        Text(
            text = label,
            color = spec.content,
            style = TextStyle(
                fontSize = spec.labelSize,
                lineHeight = spec.labelSize * 1.2f,
                lineHeightStyle = LineHeightStyle(
                    alignment = LineHeightStyle.Alignment.Center,
                    trim = LineHeightStyle.Trim.None,
                ),
                fontWeight = FontWeight.Bold,
                textAlign = TextAlign.Center,
                platformStyle = PlatformTextStyle(includeFontPadding = false),
            ),
            maxLines = 1,
        )
    }
}

/**
 * 铺满槽位的透明层：点在展开条以外的地方落在它身上并收起导航，而不是穿透到页面。
 *
 * 不着色：页面保持可见，条子照旧盖住它盖住的东西，这才是「浮在页面上」的样子。
 * 这里只把触摸接走。
 */
@Composable
private fun Scrim(onClick: () -> Unit) {
    Box(
        modifier = Modifier
            .fillMaxSize()
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
                onClick = onClick,
            ),
    )
}

/**
 * 只「观察」触摸的盒子：报告一次按下，用来重置展开条的自动收起倒计时。
 *
 * 它什么都不消费、不声明，所以每个触摸仍然会到达下面的目标。
 * 这里不能用 detectTapGestures：它的按下处理会认领指针，把下面目标需要的点击吞掉。
 */
@Composable
private fun TouchAware(onTouch: () -> Unit, content: @Composable () -> Unit) {
    val currentOnTouch by rememberUpdatedState(onTouch)
    Box(
        modifier = Modifier.pointerInput(Unit) {
            awaitEachGesture {
                awaitFirstDown(requireUnconsumed = false)
                currentOnTouch()
                // 剩下的手势归下面那一层，这里只等它抬起，不拿走任何东西。
                var pressed = true
                while (pressed) {
                    val event = awaitPointerEvent(PointerEventPass.Final)
                    pressed = event.changes.any { it.pressed }
                }
            }
        },
        content = { content() },
    )
}
