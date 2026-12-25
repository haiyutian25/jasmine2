package com.jasmine.core.designsystem.floating.nav

import androidx.compose.runtime.Immutable

/**
 * 布局交给悬浮件的活动空间，单位是像素。
 *
 * 这是「量出来的」而不是「定下来的」：只有布局知道槽位多大、dp 换算成多少像素，
 * 所以在这里测量、由外部持有者保存。所有数值都由槽位和固定尺寸推导，不依赖它被喂给谁。
 *
 * @property edgePx 悬浮件与槽位边缘保持的距离。
 * @property startRisePx 未移动前距底边的高度。
 * @property maxInsetPx 最多能横向移动多远（离开右侧边缘）。
 * @property maxRisePx 最多能纵向移动多高（离开底边）。
 * @property tapSlopPx 手指允许移动、仍算点击的距离。
 * @property measured 槽位是否已完成布局。未完成时没有可约束的区间，反向区间会抛异常。
 */
@Immutable
data class FloatingNavMetrics(
    val edgePx: Float = NO_LENGTH_PX,
    val startRisePx: Float = NO_LENGTH_PX,
    val maxInsetPx: Float = NO_LENGTH_PX,
    val maxRisePx: Float = NO_LENGTH_PX,
    val tapSlopPx: Float = NO_LENGTH_PX,
    val measured: Boolean = false,
)

/**
 * 悬浮导航的完整状态：是否展开，以及悬浮件停在哪儿。
 *
 * 状态放在组件外部，绘制它的 Composable 自己不留状态。两个长度按用户留下的值保存，
 * 所有要画的东西都在这里推导，读答案只有一个地方。
 *
 * @property expanded 导航条是否展开。
 * @property insetPx 悬浮件离开右侧边缘的横向距离（像素）。
 * @property risePx 悬浮件距底边的高度（像素）。
 * @property moved 用户是否移动过悬浮件。与两个长度分开存，因为「刚好放回原位」
 *   和「从未动过」用长度无法区分。
 * @property dragging 当前是否正在被拖动。
 * @property metrics 布局给出的活动空间。
 */
@Immutable
data class FloatingNavState(
    val expanded: Boolean = false,
    val insetPx: Float = NO_LENGTH_PX,
    val risePx: Float = NO_LENGTH_PX,
    val moved: Boolean = false,
    val dragging: Boolean = false,
    val metrics: FloatingNavMetrics = FloatingNavMetrics(),
) {
    /** 实际绘制的横向位置。 */
    val shownInsetPx: Float
        get() = (if (moved) insetPx else NO_LENGTH_PX).coerceIn(NO_LENGTH_PX, metrics.maxInsetPx)

    /** 实际绘制的纵向位置。 */
    val shownRisePx: Float
        get() = (if (moved) risePx else metrics.startRisePx)
            .coerceIn(NO_LENGTH_PX, metrics.maxRisePx)

    /**
     * 松手后靠哪一边：落在左半就贴左，落在右半就贴右，绝不停在页面中间。
     */
    val settledInsetPx: Float
        get() = if (shownInsetPx < metrics.maxInsetPx / MIDPOINT_DIVISOR) {
            NO_LENGTH_PX
        } else {
            metrics.maxInsetPx
        }

    /**
     * 绘制用的横向位置：拖动时跟着手指，其它时候贴着它归属的那一边。
     */
    val restingInsetPx: Float
        get() = if (dragging) shownInsetPx else settledInsetPx

    /** 展开导航条。 */
    fun open(): FloatingNavState = copy(expanded = true)

    /** 收起导航条。 */
    fun fold(): FloatingNavState = copy(expanded = false)

    /**
     * 悬浮件横向移动了 [dxPx]、纵向移动了 [dyPx]。
     *
     * 单次按下不算拖动，是「移动」本身开启拖动，并且从它当前绘制的位置跟着手指走。
     * 归属哪一边不在这里定：拖动期间跟着手指，松手才吸附。
     */
    fun dragged(dxPx: Float, dyPx: Float): FloatingNavState = copy(
        dragging = true,
        moved = true,
        insetPx = (shownInsetPx - dxPx).coerceIn(NO_LENGTH_PX, metrics.maxInsetPx),
        risePx = (shownRisePx - dyPx).coerceIn(NO_LENGTH_PX, metrics.maxRisePx),
    )

    /**
     * 手指抬起，只有 [moved] 为真时才算移动过。
     *
     * 吸附结果必须写回存储的 inset，而不是只影响绘制：下一次按下是从存储值开始的，
     * 否则「页面中间松手、吸附到边缘」之后，再按一下会跳回手指离开的位置。
     * 从未移动过就松手是一次点击，不改变它停的位置。
     *
     * @param moved 手指是否真的移动过悬浮件。
     */
    fun released(moved: Boolean): FloatingNavState = copy(
        dragging = false,
        insetPx = if (moved) settledInsetPx else insetPx,
    )

    /**
     * 一次没有移动过悬浮件、且距按下点 [travelledPx] 的松手，是否算点击而不是拖拽。
     *
     * @param moved 手指是否真的移动过悬浮件。
     * @param travelledPx 松手时距按下点的距离。
     */
    fun isTap(moved: Boolean, travelledPx: Float): Boolean =
        !moved && metrics.measured && travelledPx < metrics.tapSlopPx
}

/**
 * 悬浮导航可以被要求做的事。
 *
 * 悬浮件只上报手指做了什么；是否算点击、能拖到哪儿、导航条何时自动收起，
 * 全部由持有 [FloatingNavState] 的一方决定。
 */
sealed class FloatingNavAction {
    /** 悬浮件被移动了。 */
    data class Dragged(val dxPx: Float, val dyPx: Float) : FloatingNavAction()

    /** 手指抬起：是否移动过、距按下点多远。 */
    data class Released(val moved: Boolean, val travelledPx: Float) : FloatingNavAction()

    /** 点在展开的导航条之外，要求收起。 */
    data object FoldBack : FloatingNavAction()

    /** 悬浮件被触摸，用于重置自动收起倒计时。 */
    data object Interaction : FloatingNavAction()

    /** 布局给出了新的活动空间。 */
    data class MetricsChanged(val metrics: FloatingNavMetrics) : FloatingNavAction()
}

/** 长度为 0，用作默认值与所有区间的下界。 */
private const val NO_LENGTH_PX = 0f

/** 把槽位一分为二，让松手的悬浮件选择较近的一边。 */
private const val MIDPOINT_DIVISOR = 2f
