// Every measurement, curve and timing below is transcribed from the reference file
// "胶囊导航 · 两款动态底部导航栏", so the numbers are the specification itself rather than values
// of our own.
@file:Suppress("MagicNumber")

package com.jasmine.core.designsystem.floating.nav

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.Easing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.keyframes
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathMeasure
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch

/**
 * The width the icons are drawn at, from `svg.i{width:22px;height:22px}`.
 */
private val IconSize = 22.dp

/**
 * `svg.i{stroke-width:2}` on a 24 unit viewport.
 */
private const val STROKE_WIDTH_UNITS = 2f

/**
 * The side of the viewport the icon paths are drawn in.
 */
private const val VIEWPORT = 24f

/**
 * `animation:draw .8s cubic-bezier(.45,0,.2,1)`: how long one stroke takes to be traced.
 */
private const val TRACE_MILLIS = 800

/**
 * `.on svg.i *:nth-child(2){animation-delay:.18s}`: how much later each next stroke starts.
 */
private const val TRACE_STAGGER_MILLIS = 180

/**
 * `cubic-bezier(.45,0,.2,1)`, the curve the reference traces with.
 */
private val TraceEasing: Easing = CubicBezierEasing(0.45f, 0f, 0.2f, 1f)

/**
 * `@keyframes pop{0%{transform:scale(.6)}60%{transform:scale(1.25)}100%{transform:none}}`: the
 * bounce the icon makes when its tab becomes the selected one. The reference also tilts the icon at
 * the start of the bounce; that tilt is left out, so the icon only pulses.
 */
private const val POP_MILLIS = 500
private const val POP_OVERSHOOT_AT = 300
private const val POP_START_SCALE = 0.6f
private const val POP_OVERSHOOT_SCALE = 1.25f

/**
 * `button:active svg.i{transform:scale(.78)}`: how far the icon shrinks while the tab is pressed.
 */
private const val PRESS_SCALE = 0.78f
private const val PRESS_MILLIS = 180

/**
 * An icon of a tab: it is drawn stroke by stroke when its tab is selected, it pulses on the same
 * selection, and it shrinks while the tab is held down.
 *
 * The three effects are independent and run together, which is how the reference layers them: the
 * trace and the pulse begin at the same moment, and the press scale is a transition of its own.
 *
 * @param icon the strokes to draw.
 * @param tint the color of the strokes.
 * @param selected whether this icon belongs to the selected tab, which starts the trace and pulse.
 * @param pressed whether the tab is currently held down.
 * @param modifier the slot the icon occupies.
 */
@Composable
fun TracingNavIcon(
    icon: NavIcon,
    tint: Color,
    selected: Boolean,
    pressed: Boolean,
    modifier: Modifier = Modifier,
) {
    val pulse = remember { Animatable(1f) }
    PulseOnSelection(selected = selected, pulse = pulse)

    // Each stroke has its own progress, so that the second one can start later than the first. A
    // stroke that is not selected is already fully drawn.
    val traces = remember(icon) {
        List(icon.strokes.size) { Animatable(if (selected) 0f else 1f) }
    }
    TraceOnSelection(selected = selected, icon = icon, traces = traces)

    val pressScale by animateFloatAsState(
        targetValue = if (pressed) PRESS_SCALE else 1f,
        animationSpec = tween(durationMillis = PRESS_MILLIS),
        label = "navIconPress",
    )

    val stroke = remember {
        Stroke(
            width = STROKE_WIDTH_UNITS * IconSize.value / VIEWPORT,
            cap = StrokeCap.Round,
            join = StrokeJoin.Round,
        )
    }
    val measure = remember { PathMeasure() }

    Canvas(
        modifier = modifier
            .graphicsLayer {
                val total = pulse.value * pressScale
                scaleX = total
                scaleY = total
            },
    ) {
        drawTraced(icon = icon, traces = traces, tint = tint, stroke = stroke, measure = measure)
    }
}

/**
 * Runs the pulse of the reference on selection: from `scale(.6)` through `scale(1.25)` back to its
 * own size.
 *
 * @param selected whether the tab is the selected one.
 * @param pulse the value the icon is scaled by.
 */
@Composable
private fun PulseOnSelection(selected: Boolean, pulse: Animatable<Float, *>) {
    LaunchedEffect(selected) {
        if (!selected) {
            pulse.snapTo(1f)
            return@LaunchedEffect
        }
        pulse.snapTo(POP_START_SCALE)
        pulse.animateTo(
            targetValue = 1f,
            animationSpec = keyframes {
                durationMillis = POP_MILLIS
                POP_OVERSHOOT_SCALE at POP_OVERSHOOT_AT
                1f at POP_MILLIS
            },
        )
    }
}

/**
 * Walks every stroke of the icon from its start to its end, each one starting a little later than
 * the one before it.
 *
 * @param selected whether the tab is the selected one, which restarts the trace.
 * @param icon the strokes to walk.
 * @param traces the progress of each stroke, from nothing drawn to fully drawn.
 */
@Composable
private fun TraceOnSelection(
    selected: Boolean,
    icon: NavIcon,
    traces: List<Animatable<Float, *>>,
) {
    LaunchedEffect(selected, icon) {
        if (!selected) {
            traces.forEach { it.snapTo(1f) }
            return@LaunchedEffect
        }
        coroutineScope {
            traces.forEachIndexed { index, trace ->
                launch {
                    trace.snapTo(0f)
                    trace.animateTo(
                        targetValue = 1f,
                        animationSpec = tween(
                            durationMillis = TRACE_MILLIS,
                            delayMillis = index * TRACE_STAGGER_MILLIS,
                            easing = TraceEasing,
                        ),
                    )
                }
            }
        }
    }
}

/**
 * Draws the strokes that have been walked so far.
 *
 * A stroke that has not started is skipped, one that has finished is drawn whole, and one that is
 * in the middle is cut at the distance its progress reaches: that is what makes it grow from its
 * start to its end instead of fading in.
 *
 * @param icon the strokes to draw.
 * @param traces the progress of each stroke.
 * @param tint the color of the strokes.
 * @param stroke the pen the strokes are drawn with.
 * @param measure the measure reused to find the length of a stroke.
 */
private fun DrawScope.drawTraced(
    icon: NavIcon,
    traces: List<Animatable<Float, *>>,
    tint: Color,
    stroke: Stroke,
    measure: PathMeasure,
) {
    scale(scale = size.minDimension / VIEWPORT, pivot = Offset.Zero) {
        icon.strokes.forEachIndexed { index, path ->
            val progress = traces[index].value
            if (progress <= 0f) return@forEachIndexed
            if (progress >= 1f) {
                drawPath(path = path, color = tint, style = stroke)
                return@forEachIndexed
            }
            measure.setPath(path, false)
            val partial = Path()
            measure.getSegment(
                startDistance = 0f,
                stopDistance = measure.length * progress,
                destination = partial,
                startWithMoveTo = true,
            )
            drawPath(path = partial, color = tint, style = stroke)
        }
    }
}
