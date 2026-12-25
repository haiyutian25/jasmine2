package com.jasmine.core.designsystem

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.graphics.Rect
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import android.view.View
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect as ComposeRect
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.IntSize
import androidx.core.graphics.createBitmap
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

/**
 * 主题切换的圆形扩散，和原型一致。
 *
 * 原型里始终只有「深色」这一层被圆形裁着：变深色时圆从控件往外长，
 * 变浅色时还是同一个圆往控件里收——浅色是从画面外面渗回来的，不是从控件再长一遍。
 */
fun interface ThemeReveal {
    /**
     * @param originInWindow 圆的中心（窗口坐标，px），一般传点中控件的中心。
     * @param toDark 目标是深色就向外扩，目标是浅色就向内收。
     * @param applyTheme 旧画面拍好之后才调用，这样换色时屏幕上没有一帧新配色的闪动。
     */
    fun revealFrom(originInWindow: Offset, toDark: Boolean, applyTheme: () -> Unit)
}

/** 由应用根节点提供；没有提供时（预览、单测）调用方直接换主题即可。 */
val LocalThemeReveal = staticCompositionLocalOf<ThemeReveal?> { null }

/** 原型是 0.7s，实测偏快，放慢到 0.9s；缓动仍用原型的 cubic-bezier(.65,0,.35,1)。 */
private const val RevealMillis = 900
private val RevealEasing = CubicBezierEasing(0.65f, 0f, 0.35f, 1f)

/**
 * 把 [content] 包起来并接管主题切换动画。
 *
 * 做法：点中时就地截一张当前窗口的图；换好主题后把这张图盖在新界面之上，
 * 只露出「圆内」或「圆外」的一块——旧配色留在截图里，新配色是下面真正的界面。
 */
@Composable
fun ThemeRevealHost(
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    var frame by remember { mutableStateOf<RevealFrame?>(null) }
    var area by remember { mutableStateOf<CaptureArea?>(null) }

    /** 拍一张当前窗口贴上去，然后让半径跑完。 */
    fun play(snapshot: ImageBitmap, origin: Offset, toDark: Boolean, applyTheme: () -> Unit) {
        val next = RevealFrame(snapshot, origin, toDark)
        // 先挂上新画面再换色：同一帧里完成，旧截图不会晚一帧才盖上去
        frame = next
        applyTheme()
        next.job = scope.launch {
            next.progress.animateTo(1f, tween(RevealMillis, easing = RevealEasing))
            if (frame === next) frame = null
        }
    }

    fun captureAndPlay(origin: Offset, toDark: Boolean, applyTheme: () -> Unit) {
        val snapshotArea = area
        val activity = view.context.findActivity()
        if (snapshotArea == null || activity == null) {
            applyTheme()
            return
        }
        captureWindow(activity, snapshotArea) { snapshot ->
            if (snapshot == null) {
                applyTheme()
            } else {
                play(
                    snapshot = snapshot,
                    origin = origin - Offset(
                        snapshotArea.x.toFloat(),
                        snapshotArea.y.toFloat(),
                    ),
                    toDark = toDark,
                    applyTheme = applyTheme,
                )
            }
        }
    }

    val reveal = remember(view) {
        ThemeReveal { originInWindow, toDark, applyTheme ->
            val running = frame
            if (running == null) {
                captureAndPlay(originInWindow, toDark, applyTheme)
            } else {
                // 上一轮还没走完：先把它收尾，隔两帧让画面干净再重拍。
                // 直接在扩散中途截图，拍到的会是一半旧一半新的画面。
                running.job?.cancel()
                frame = null
                scope.launch {
                    withFrameNanos { }
                    withFrameNanos { }
                    captureAndPlay(originInWindow, toDark, applyTheme)
                }
            }
        }
    }

    Box(
        modifier = modifier
            .fillMaxSize()
            .onGloballyPositioned { coordinates ->
                val position = coordinates.positionInWindow()
                val next = CaptureArea(
                    x = position.x.roundToInt(),
                    y = position.y.roundToInt(),
                    width = coordinates.size.width,
                    height = coordinates.size.height,
                )
                if (area != next) area = next
            },
    ) {
        CompositionLocalProvider(LocalThemeReveal provides reveal) {
            content()
        }
        frame?.let { RevealOverlay(frame = it) }
    }
}

/** 旧画面：截图、圆心（相对本组件左上角）、扩散方向。 */
private class RevealFrame(
    val image: ImageBitmap,
    val origin: Offset,
    val toDark: Boolean,
) {
    val progress = Animatable(0f)
    var job: Job? = null
}

/** 截图范围（窗口坐标，px）。 */
private data class CaptureArea(val x: Int, val y: Int, val width: Int, val height: Int)

@Composable
private fun RevealOverlay(frame: RevealFrame) {
    Canvas(Modifier.fillMaxSize()) {
        // 读到 Animatable 的值只重画不重组，动画期间不跑组合
        val progress = frame.progress.value
        val maxRadius = maxRadiusFor(frame.origin, size.width, size.height)
        if (frame.toDark) {
            // 变深色：圆从控件往外长，旧画面留在圆外
            val radius = maxRadius * progress
            // 矩形减掉圆 = 圆环，用 even-odd 填充规则算区域再走普通的 Intersect 裁剪。
            // Region.Op.DIFFERENCE 在硬件加速下不生效，整张截图会被裁掉，效果退化成瞬间换色。
            val ring = Path().apply {
                fillType = PathFillType.EvenOdd
                addRect(ComposeRect(Offset.Zero, size))
                addOval(ComposeRect(center = frame.origin, radius = radius))
            }
            clipPath(ring) {
                drawSnapshot(frame, size.width, size.height)
            }
        } else {
            // 变浅色：同一个圆往控件里收，浅色从画面外面渗回来
            val radius = maxRadius * (1f - progress)
            val disc = Path().apply {
                addOval(ComposeRect(center = frame.origin, radius = radius))
            }
            clipPath(disc) {
                drawSnapshot(frame, size.width, size.height)
            }
        }
    }
}

/** 把旧画面按组件当前尺寸铺满。 */
private fun DrawScope.drawSnapshot(frame: RevealFrame, width: Float, height: Float) {
    drawImage(
        image = frame.image,
        dstSize = IntSize(width.roundToInt(), height.roundToInt()),
        filterQuality = FilterQuality.Low,
    )
}

/** 圆心到最远那个角的距离：走完时圆必须把整块画面盖满（或退干净）。 */
private fun maxRadiusFor(origin: Offset, width: Float, height: Float): Float = maxOf(
    (Offset(0f, 0f) - origin).getDistance(),
    (Offset(width, 0f) - origin).getDistance(),
    (Offset(0f, height) - origin).getDistance(),
    (Offset(width, height) - origin).getDistance(),
)

/**
 * 把 [area] 这段窗口截成位图。失败（比如窗口还没画出来）时回调 null，调用方直接换主题。
 */
private fun captureWindow(
    activity: Activity,
    area: CaptureArea,
    onCaptured: (ImageBitmap?) -> Unit,
) {
    if (area.width <= 0 || area.height <= 0) {
        onCaptured(null)
        return
    }
    val bitmap = createBitmap(area.width, area.height)
    val source = Rect(area.x, area.y, area.x + area.width, area.y + area.height)
    PixelCopy.request(
        activity.window,
        source,
        bitmap,
        { result ->
            if (result == PixelCopy.SUCCESS) {
                onCaptured(bitmap.asImageBitmap())
            } else {
                bitmap.recycle()
                onCaptured(null)
            }
        },
        Handler(Looper.getMainLooper()),
    )
}

private fun Context.findActivity(): Activity? {
    var context: Context? = this
    while (context is ContextWrapper) {
        if (context is Activity) return context
        context = context.baseContext
    }
    return null
}
