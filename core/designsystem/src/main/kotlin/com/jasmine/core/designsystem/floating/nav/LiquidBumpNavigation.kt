// Every measurement, curve and filter value below is transcribed from the reference file
// "胶囊导航 · 两款动态底部导航栏", so the numbers are the specification itself rather than values
// of our own.
@file:Suppress("MagicNumber")

package com.jasmine.core.designsystem.floating.nav

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationVector1D
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.Easing
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch

/**
 * `.n3-b{width:54px}`: the width of one tab.
 */
internal val LiquidTabWidth: Dp = 54.dp

/**
 * `.n3{height:64px}`: the height of the bar, which is also the height of a tab.
 */
internal val LiquidBarHeight: Dp = 64.dp

/**
 * `.n3-row{left:8px}` and `.n3-bu{left:8px}`: the inset of the row of tabs and of the bump.
 */
internal val LiquidBarPadding: Dp = 8.dp

/**
 * `.n3-bar{border-radius:32px}` on a `64px` bar: half its height, so the ends are round.
 */
internal val LiquidBarCornerRadius: Dp = 32.dp

/**
 * `.n3-bu{width:54px;height:54px}`: the diameter of the bump.
 */
internal val LiquidBumpSize: Dp = 54.dp

/**
 * `.n3-bu{top:-14px}`: how far the bump reaches above the bar.
 */
internal val LiquidBumpRise: Dp = 14.dp

/**
 * `.n3-dot{width:44px;height:44px}`: the diameter of the accent dot.
 */
internal val LiquidDotSize: Dp = 44.dp

/**
 * `.n3-dot{top:-8px}`: how far the accent dot reaches above the bar.
 */
internal val LiquidDotRise: Dp = 8.dp

/**
 * `.n3-dot{left:13px}` against `.n3-bu{left:8px}`: the inset of the dot inside the bump, which is
 * what centres a 44dp dot in a 54dp bump.
 */
internal val LiquidDotInset: Dp = 5.dp

/**
 * `svg.i{width:22px;height:22px}`.
 */
private val IconSize: Dp = 22.dp

/**
 * `.n3-b.on{transform:translateY(-18px)}`: how far the whole tab rises, which carries its icon
 * into the bump.
 */
private val TabLift: Dp = 18.dp

/**
 * `.n3-lb{bottom:9px}`: the distance from the bottom of the bar to the bottom of the label.
 */
private val LabelBottom: Dp = 9.dp

/**
 * `.n3-lb{width:54px}`: the label box is as wide as a tab, with its text centred in it.
 */
private val LabelWidth: Dp = 54.dp

/**
 * `.n3-lb{font-size:12px;font-weight:700}`.
 */
private val LabelFontSize = 12.sp
private val LabelLineHeight = 14.sp

private const val LEAD_MILLIS = 380
private const val TRAIL_MILLIS = 700
private const val DOT_MILLIS = 450
private const val TAB_MILLIS = 500
private const val ICON_COLOR_MILLIS = 300
private const val LABEL_MILLIS = 500
private const val LABEL_DELAY_MILLIS = 120

/**
 * `.n3-bu.a{transition:transform .38s cubic-bezier(.4,1.3,.6,1)}`: the copy of the bump that leads.
 */
private val BumpLeadEasing: Easing = CubicBezierEasing(0.4f, 1.3f, 0.6f, 1f)

/**
 * `.n3-bu.b{transition:transform .7s cubic-bezier(.3,1.2,.5,1)}`: the copy that trails. The two
 * curves together are what stretches the shape while it travels and settles it late.
 */
private val BumpTrailEasing: Easing = CubicBezierEasing(0.3f, 1.2f, 0.5f, 1f)

/**
 * `.n3-dot{transition:transform .45s cubic-bezier(.4,1.4,.6,1)}`.
 */
private val DotEasing: Easing = CubicBezierEasing(0.4f, 1.4f, 0.6f, 1f)

/**
 * `.n3-b{transition:transform .5s cubic-bezier(.34,1.5,.64,1)}`.
 */
private val TabEasing: Easing = CubicBezierEasing(0.34f, 1.5f, 0.64f, 1f)

/**
 * `.n3-lb{animation:lb .5s cubic-bezier(.3,1.5,.5,1)}`.
 */
private val LabelEasing: Easing = CubicBezierEasing(0.3f, 1.5f, 0.5f, 1f)

/**
 * The bottom navigation drawn as a bar with a bump that stretches towards the selected tab.
 *
 * The shape is not a circle placed on top of the bar. In the reference the bar and both copies of
 * the bump live in one layer, and that layer runs through `filter:url(#goo)`: the whole layer is
 * blurred, then cut back to a hard edge at an alpha threshold. What survives the threshold at each
 * junction is a fillet, and it appears on its own as the copies move apart. The same two steps are
 * run here, with `BlurMaskFilter` for the blur and a `ColorMatrixColorFilter` holding the matrix of
 * the reference for the threshold, so this is the same computation and not a drawing that imitates
 * its result.
 *
 * The label is a child of the bar, exactly as `.n3-lb` is. It is the tab that rises on selection
 * (`translateY(-18px)`), not the label, so the two must not share a column: doing that carries the
 * label up with the icon and out of the bar.
 *
 * @param tabs the destinations, in the order they are drawn.
 * @param selectedIndex the tab that is currently open.
 * @param label the text drawn at the foot of the selected tab.
 * @param icon the icon of a tab.
 * @param onSelect called with the index of the tab the user picked.
 */
@Composable
internal fun <T> LiquidBumpBar(
    tabs: List<T>,
    selectedIndex: Int,
    label: @Composable (T) -> String,
    icon: @Composable (T) -> NavIcon,
    onSelect: (Int) -> Unit,
    spec: NavSpec,
    modifier: Modifier = Modifier,
) {
    val accent = spec.accent
    val onAccent = spec.onAccent
    val barColor = spec.barColor
    val idleIconColor = spec.content

    // `.n3{width:286px}` for five tabs: the bar is the tabs plus the padding at both ends.
    val width = LiquidTabWidth * tabs.size + LiquidBarPadding * 2

    // The two copies of the bump and the dot travel to the same place on three different curves,
    // which is the whole of the stretch: the leading copy arrives first and the other catches up.
    val lead = remember { Animatable(selectedIndex.toFloat()) }
    val trail = remember { Animatable(selectedIndex.toFloat()) }
    val dot = remember { Animatable(selectedIndex.toFloat()) }
    MoveBump(selectedIndex = selectedIndex, lead = lead, trail = trail, dot = dot)

    Box(
        modifier = modifier
            .width(width)
            .height(LiquidBarHeight),
    ) {
        GooLayer(
            lead = lead.value,
            trail = trail.value,
            dot = dot.value,
            tabCount = tabs.size,
            barColor = barColor,
            dotColor = accent,
            outlineColor = spec.outline,
        )

        // `.n3-row{left:8px;top:0}`: the tabs sit in the padding, filling the height of the bar.
        Row(
            modifier = Modifier
                .offset(x = LiquidBarPadding)
                .height(LiquidBarHeight),
        ) {
            tabs.forEachIndexed { index, tab ->
                NavigationTab(
                    icon = icon(tab),
                    selected = index == selectedIndex,
                    selectedColor = onAccent,
                    idleIconColor = idleIconColor,
                    onClick = { onSelect(index) },
                )
            }
        }

        // `.n3-lb{bottom:9px}`: pinned to the bottom edge of the bar and left where it is while the
        // tab above it rises. Keying it on the selection replays its entrance on every pick, which
        // is what the reference does by remounting the element.
        if (selectedIndex in tabs.indices) {
            key(selectedIndex) {
                TabLabel(
                    text = label(tabs[selectedIndex]),
                    color = accent,
                    modifier = Modifier
                        .align(Alignment.BottomStart)
                        .offset(
                            x = LiquidBarPadding + LiquidTabWidth * selectedIndex,
                            y = -LabelBottom,
                        )
                        .width(LabelWidth),
                )
            }
        }
    }
}

/**
 * Drives the three copies towards the selected tab.
 *
 * @param selectedIndex the tab the bar is moving to.
 * @param lead the bump copy that arrives first.
 * @param trail the bump copy that arrives last.
 * @param dot the accent dot.
 */
@Composable
private fun MoveBump(
    selectedIndex: Int,
    lead: Animatable<Float, AnimationVector1D>,
    trail: Animatable<Float, AnimationVector1D>,
    dot: Animatable<Float, AnimationVector1D>,
) {
    LaunchedEffect(selectedIndex) {
        coroutineScope {
            launch {
                lead.animateTo(
                    targetValue = selectedIndex.toFloat(),
                    animationSpec = tween(durationMillis = LEAD_MILLIS, easing = BumpLeadEasing),
                )
            }
            launch {
                trail.animateTo(
                    targetValue = selectedIndex.toFloat(),
                    animationSpec = tween(durationMillis = TRAIL_MILLIS, easing = BumpTrailEasing),
                )
            }
            launch {
                dot.animateTo(
                    targetValue = selectedIndex.toFloat(),
                    animationSpec = tween(durationMillis = DOT_MILLIS, easing = DotEasing),
                )
            }
        }
    }
}

/**
 * One tab: `54x64` with its icon centred in it, rising as a whole when it is the selected one, as
 * `.n3-b.on{transform:translateY(-18px)}` does.
 */
@Composable
private fun NavigationTab(
    icon: NavIcon,
    selected: Boolean,
    selectedColor: Color,
    idleIconColor: Color,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val iconColor by animateColorAsState(
        targetValue = if (selected) selectedColor else idleIconColor,
        animationSpec = tween(durationMillis = ICON_COLOR_MILLIS),
        label = "liquidTabIconColor",
    )
    val lift by animateDpAsState(
        targetValue = if (selected) -TabLift else 0.dp,
        animationSpec = tween(durationMillis = TAB_MILLIS, easing = TabEasing),
        label = "liquidTabLift",
    )

    Box(
        modifier = Modifier
            .width(LiquidTabWidth)
            .height(LiquidBarHeight)
            .offset { IntOffset(0, lift.roundToPx()) }
            .selectable(
                selected = selected,
                interactionSource = interactionSource,
                indication = null,
                role = Role.Tab,
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        TracingNavIcon(
            icon = icon,
            tint = iconColor,
            selected = selected,
            pressed = pressed,
            modifier = Modifier.size(IconSize),
        )
    }
}

/**
 * The label at the foot of the selected tab, entering with the `lb` keyframes of the reference:
 * `opacity 0`, `translateY(8px)` and `scale(.8)` to its final place.
 *
 * The font padding is turned off because that is what the browser does: with the padding Android
 * adds by default, the glyphs of a 12sp type sit lower than the line the reference measured, and
 * the text drops out of the bar.
 */
@Composable
private fun TabLabel(
    text: String,
    color: Color,
    modifier: Modifier = Modifier,
) {
    val progress = remember { Animatable(0f) }
    LaunchedEffect(Unit) {
        progress.animateTo(
            targetValue = 1f,
            animationSpec = tween(
                durationMillis = LABEL_MILLIS,
                delayMillis = LABEL_DELAY_MILLIS,
                easing = LabelEasing,
            ),
        )
    }

    Text(
        text = text,
        color = color,
        style = TextStyle(
            fontSize = LabelFontSize,
            lineHeight = LabelLineHeight,
            lineHeightStyle = LineHeightStyle(
                alignment = LineHeightStyle.Alignment.Center,
                trim = LineHeightStyle.Trim.None,
            ),
            fontWeight = FontWeight.Bold,
            textAlign = TextAlign.Center,
            platformStyle = PlatformTextStyle(includeFontPadding = false),
        ),
        maxLines = 1,
        modifier = modifier.graphicsLayer {
            alpha = progress.value
            translationY = (1f - progress.value) * LABEL_RISE_PX
            val scale = LABEL_START_SCALE + (1f - LABEL_START_SCALE) * progress.value
            scaleX = scale
            scaleY = scale
        },
    )
}

/**
 * `translateY(8px)` of the `lb` keyframes, in pixels of the drawing layer.
 */
private const val LABEL_RISE_PX = 8f
private const val LABEL_START_SCALE = 0.8f
