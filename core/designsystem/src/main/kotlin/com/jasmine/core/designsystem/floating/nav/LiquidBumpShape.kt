// Every measurement and filter value below is transcribed from the reference file
// "胶囊导航 · 两款动态底部导航栏", so the numbers are the specification itself rather than values
// of our own.
@file:Suppress("MagicNumber")

package com.jasmine.core.designsystem.floating.nav

import android.graphics.BlurMaskFilter
import android.graphics.ColorMatrix
import android.graphics.ColorMatrixColorFilter
import android.graphics.Paint
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.asAndroidPath
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp

/**
 * The measurements of the melted shape, resolved to pixels once so that the drawing can be read
 * without a conversion on every line.
 *
 * The positions are included because every shape of the bar is a function of them: they are what
 * the animation changes, and everything else is fixed by the reference.
 *
 * @property padding the inset of the row of tabs and of the bump.
 * @property step the distance between two tabs.
 * @property barWidth the full width of the bar.
 * @property barRadius the radius of the ends of the bar.
 * @property bumpRise how far a bump reaches above the bar.
 * @property bumpSize the diameter of a bump.
 * @property dotRise how far the accent dot reaches above the bar.
 * @property dotSize the diameter of the accent dot.
 * @property dotInset the inset of the accent dot inside a bump.
 * @property border the width of the hairline the bar is outlined with.
 * @property margin the room left around the shape for the blur.
 * @property gooRadius the blur radius that stands for `stdDeviation="7"`.
 * @property thresholdMatrix the matrix that turns the blurred group back into a hard edge.
 * @property lead the position of the bump copy that arrives first, in tabs.
 * @property trail the position of the bump copy that arrives last, in tabs.
 * @property dot the position of the accent dot, in tabs.
 */
private data class GooGeometry(
    val padding: Float,
    val step: Float,
    val barWidth: Float,
    val barRadius: Float,
    val bumpRise: Float,
    val bumpSize: Float,
    val dotRise: Float,
    val dotSize: Float,
    val dotInset: Float,
    val border: Float,
    val margin: Float,
    val gooRadius: Float,
    val thresholdMatrix: ColorMatrix,
    val lead: Float,
    val trail: Float,
    val dot: Float,
)

/**
 * `feGaussianBlur stdDeviation="7"`: the standard deviation of the blur that melts the bar and the
 * bumps into one shape.
 */
private val GooBlurSigma = 7.dp

/**
 * How much room the blurred layer needs beyond its shape on every side.
 *
 * The bump reaches 14dp above the bar and the blur spreads about three sigma further, so the layer
 * is drawn this much larger than the shape before it is cut back to an edge.
 */
private val GooMargin = 40.dp

/**
 * The hairline around the bar, the same one the folded button carries: `1dp` of the
 * `outlineVariant` role, so that the piece keeps the same outline whether it is folded or open.
 */
private val BarBorderWidth = 1.dp

/**
 * The last row of `feColorMatrix values="... 0 0 0 22 -9"`.
 *
 * The filter works in the 0..1 space, so its output is `alpha' = 22 * alpha - 9`: every part of the
 * blurred layer that is less than 9/22 covered is cut away, and the rest is pushed to full
 * coverage. That threshold is what turns the soft blur back into a hard edge and welds the bumps to
 * the bar, leaving a fillet at each junction. The offset is scaled to 0..255 for the Android
 * matrix.
 */
private const val GOO_ALPHA_SCALE = 22f
private const val GOO_ALPHA_OFFSET = -9f * 255f

/**
 * `BlurMaskFilter` is given a radius, while CSS and SVG speak in the sigma of a Gaussian. Skia
 * relates the two as `sigma = 0.57735 * radius + 0.5`, so this inverts that.
 *
 * @param sigmaPx the standard deviation of the blur, in pixels.
 */
private fun sigmaToRadius(sigmaPx: Float): Float =
    ((sigmaPx - 0.5f) / 0.57735f).coerceAtLeast(0.1f)

/**
 * The bar and both copies of the bump, run through the gooey filter of the reference, with the
 * accent dot drawn after the melt so that it keeps its own hard edge.
 *
 * @param lead the position of the bump copy that arrives first, in tabs.
 * @param trail the position of the bump copy that arrives last, in tabs.
 * @param dot the position of the accent dot, in tabs.
 * @param tabCount how many tabs the bar holds.
 * @param barColor the color of the bar.
 * @param dotColor the color of the accent dot.
 * @param outlineColor the color of the hairline around the bar.
 */
@Composable
internal fun GooLayer(
    lead: Float,
    trail: Float,
    dot: Float,
    tabCount: Int,
    barColor: Color,
    dotColor: Color,
    outlineColor: Color,
) {
    val density = LocalDensity.current
    val geometry = with(density) {
        GooGeometry(
            padding = LiquidBarPadding.toPx(),
            step = LiquidTabWidth.toPx(),
            barWidth = LiquidTabWidth.toPx() * tabCount + LiquidBarPadding.toPx() * 2,
            barRadius = LiquidBarCornerRadius.toPx(),
            bumpRise = LiquidBumpRise.toPx(),
            bumpSize = LiquidBumpSize.toPx(),
            dotRise = LiquidDotRise.toPx(),
            dotSize = LiquidDotSize.toPx(),
            dotInset = LiquidDotInset.toPx(),
            border = BarBorderWidth.toPx(),
            margin = GooMargin.toPx(),
            gooRadius = sigmaToRadius(GooBlurSigma.toPx()),
            thresholdMatrix = gooThresholdMatrix(),
            lead = lead,
            trail = trail,
            dot = dot,
        )
    }

    Canvas(modifier = Modifier.fillMaxSize()) {
        drawMeltedShape(
            geometry = geometry,
            barColor = barColor,
            dotColor = dotColor,
            outlineColor = outlineColor,
        )
    }
}

/**
 * Draws the hairline, the melted bar with its two bumps, and then the dot.
 *
 * @param geometry the measurements and the three positions, already in pixels.
 * @param barColor the color of the bar.
 * @param dotColor the color of the accent dot.
 * @param outlineColor the color of the hairline around the bar.
 */
private fun DrawScope.drawMeltedShape(
    geometry: GooGeometry,
    barColor: Color,
    dotColor: Color,
    outlineColor: Color,
) {
    val native = drawContext.canvas.nativeCanvas

    // The threshold rides on the layer rather than on the paint that draws into it, because that is
    // the order the reference applies the two steps in: the group is blurred as it is drawn, and
    // the whole blurred image is then cut back to a hard edge when the layer is composed. Putting
    // the threshold on the drawing paint instead would blur the outline of the bar and leave it
    // soft, which is what the bar must not be.
    val threshold = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        colorFilter = ColorMatrixColorFilter(geometry.thresholdMatrix)
    }

    // The hairline is the same group drawn one more time, a hairline larger and in the colour of
    // the outline, with the bar then painted over it: what stays visible is a ring of exactly that
    // width, and because the ring is a melt of its own it follows the fillets where a bump meets
    // the bar, which a stroke of the two shapes would not.
    val ringLayer = native.saveLayer(
        -geometry.margin,
        -geometry.margin,
        size.width + geometry.margin,
        size.height + geometry.margin,
        threshold,
    )
    val ring = gooPaint(geometry, outlineColor)
    native.drawRoundRect(
        -geometry.border,
        -geometry.border,
        geometry.barWidth + geometry.border,
        size.height + geometry.border,
        geometry.barRadius + geometry.border,
        geometry.barRadius + geometry.border,
        ring,
    )
    native.drawPath(geometry.bumpsPath(inflate = geometry.border).asAndroidPath(), ring)
    native.restoreToCount(ringLayer)

    val layer = native.saveLayer(
        -geometry.margin,
        -geometry.margin,
        size.width + geometry.margin,
        size.height + geometry.margin,
        threshold,
    )

    // `feGaussianBlur` of the group of the bar and both bumps, drawn with one blur paint so that
    // the blur sees them together and the threshold can weld them where they overlap.
    val goo = gooPaint(geometry, barColor)
    native.drawRoundRect(
        0f,
        0f,
        geometry.barWidth,
        size.height,
        geometry.barRadius,
        geometry.barRadius,
        goo,
    )
    native.drawPath(geometry.bumpsPath().asAndroidPath(), goo)

    native.restoreToCount(layer)

    // `.n3-dot` is a sibling of the filtered group in the reference, so it keeps a hard edge of its
    // own instead of being melted into the bar.
    drawAccentDot(canvas = native, geometry = geometry, color = dotColor)
}

/**
 * The two copies of the bump, as one path. Each is an oval of the bump size, placed at `left:8px`
 * and `top:-14px` of the bar plus however far its own animation has carried it.
 *
 * @param inflate how much larger than the shape the ovals are drawn, which is how the hairline is
 * given its width.
 */
private fun GooGeometry.bumpsPath(inflate: Float = 0f): Path = Path().apply {
    for (position in floatArrayOf(lead, trail)) {
        addOval(
            Rect(
                offset = Offset(
                    x = padding + step * position - inflate,
                    y = -bumpRise - inflate,
                ),
                size = Size(bumpSize + inflate * 2f, bumpSize + inflate * 2f),
            ),
        )
    }
}

/**
 * Draws the accent dot, after the melted shape so that it sits on top of it.
 *
 * @param canvas the canvas of the navigation.
 * @param geometry the measurements and the position of the dot, already in pixels.
 * @param color the color of the dot.
 */
private fun drawAccentDot(
    canvas: android.graphics.Canvas,
    geometry: GooGeometry,
    color: Color,
) {
    val centerX = geometry.padding +
        geometry.step * geometry.dot +
        geometry.dotInset +
        geometry.dotSize / 2f
    val centerY = -geometry.dotRise + geometry.dotSize / 2f
    canvas.drawCircle(
        centerX,
        centerY,
        geometry.dotSize / 2f,
        Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = color.toArgb() },
    )
}

/**
 * The paint that blurs the group of the bar and its bumps, which is the first of the two steps of
 * `filter:url(#goo)`.
 *
 * It carries the blur and nothing else: the reference blurs the group and then runs the *result*
 * through `feColorMatrix`, so the threshold belongs on the layer that composes the group, not here.
 * A paint that both blurred and thresholded a shape would blur the shape's own outline and leave it
 * soft, which is what must not happen to the edges of the bar.
 *
 * @param geometry the measurements, already in pixels.
 * @param color the color of the bar.
 */
private fun gooPaint(geometry: GooGeometry, color: Color): Paint =
    Paint(Paint.ANTI_ALIAS_FLAG).apply {
        this.color = color.toArgb()
        maskFilter = BlurMaskFilter(geometry.gooRadius, BlurMaskFilter.Blur.NORMAL)
    }

/**
 * The matrix of the reference's `feColorMatrix`, which is the second step: it turns the blurred
 * group back into a shape with a hard edge.
 *
 * The red, green and blue rows are the identity, so the color is left alone. The alpha row is
 * `0 0 0 22 -9`, which scales the coverage of the blurred group and lifts it off zero: everything
 * below the threshold vanishes and the rest is pushed to solid. That is what makes the blurred bar
 * sharp again, and what welds a bump to the bar with a fillet at the junction.
 */
private fun gooThresholdMatrix(): ColorMatrix = ColorMatrix(
    floatArrayOf(
        1f, 0f, 0f, 0f, 0f,
        0f, 1f, 0f, 0f, 0f,
        0f, 0f, 1f, 0f, 0f,
        0f, 0f, 0f, GOO_ALPHA_SCALE, GOO_ALPHA_OFFSET,
    ),
)
