// Every measurement and curve below is transcribed from the reference file
// "胶囊导航 · 两款动态底部导航栏", so the numbers are the specification itself rather than values
// of our own.
@file:Suppress("MagicNumber")

package com.jasmine.core.designsystem.floating.nav

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.Easing
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt

/**
 * `.n1-b{width:54px;height:54px}`: the square of one tab, which is also the square of the
 * indicator. The tabs sit next to each other with no gap, so the row is this times the tab count.
 */
private val TabSize: Dp = 54.dp

/**
 * `.cap{padding:8px}`: the inset of the row of tabs, and the inset of the indicator.
 */
private val CapsulePadding: Dp = 8.dp

/**
 * `svg.i{width:22px;height:22px}`.
 */
private val IconSize: Dp = 22.dp

/**
 * `.n1-b.on .ic{transform:translateY(-6px)}`: how far the icon of the selected tab rises from the
 * centre of its own square.
 */
private val IconLift: Dp = 6.dp

/**
 * Where the label sits, measured from the top of a tab.
 *
 * `.n1-lb{top:43px}` is measured against the capsule, whose padding is already applied at that
 * point, so the distance left over to the tab itself is `43 - 8 = 35`.
 */
private val LabelTop: Dp = 35.dp

/**
 * `.n1-lb{width:54px}`: the label box is as wide as a tab, and its text is centred in it, which is
 * what puts the label in the middle of the indicator.
 */
private val LabelWidth: Dp = 54.dp

/**
 * `.n1-lb{font-size:10px;line-height:12px}`.
 */
private val LabelFontSize = 10.sp
private val LabelLineHeight = 12.sp

/**
 * `.cap{border:1px solid var(--line)}`.
 */
private val CapsuleBorderWidth: Dp = 1.dp

private const val INDICATOR_MILLIS = 550
private const val ICON_COLOR_MILLIS = 300
private const val ICON_LIFT_MILLIS = 450
private const val LABEL_MILLIS = 450
private const val LABEL_DELAY_MILLIS = 120
private const val POP_MILLIS = 500
private const val POP_OVERSHOOT_AT = 300

/**
 * `cubic-bezier(.34,1.5,.64,1)`, the curve of both the indicator and the icon lift. Its second
 * control point is above one, which is what makes them pass their destination and settle back.
 */
private val OvershootEasing: Easing = CubicBezierEasing(0.34f, 1.5f, 0.64f, 1f)

/**
 * `cubic-bezier(.3,1.5,.5,1)`, the curve the reference gives the label entrance.
 */
private val LabelEasing: Easing = CubicBezierEasing(0.3f, 1.5f, 0.5f, 1f)

/**
 * The bottom navigation drawn as a capsule with a round indicator that springs to the selected tab.
 *
 * The layout is the one the reference uses, and the part that matters is that the label is **not**
 * inside a tab: `.n1-lb` is a child of `.cap`, positioned against it. The icon is and stays centred
 * in its own 54dp square. Laying the two out as a column instead makes them share one centre, which
 * moves the icon off the middle of the indicator and pushes the label out of it.
 *
 * @param tabs the destinations, in the order they are drawn.
 * @param selectedIndex the tab that is currently open.
 * @param label the text drawn in the indicator of the selected tab.
 * @param icon the icon of a tab.
 * @param onSelect called with the index of the tab the user picked.
 */
@Composable
internal fun <T> SpringCapsuleBar(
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
    val capsuleColor = spec.barColor
    val outlineColor = spec.outline
    val idleIconColor = spec.content

    // `.n1-ind{transition:transform .55s ...}`: the indicator travels from where it is to where it
    // is going, so it overshoots on the way instead of being redrawn at the new tab.
    val indicator = remember { Animatable(selectedIndex.toFloat()) }
    LaunchedEffect(selectedIndex) {
        indicator.animateTo(
            targetValue = selectedIndex.toFloat(),
            animationSpec = tween(durationMillis = INDICATOR_MILLIS, easing = OvershootEasing),
        )
    }

    val capsuleShape = RoundedCornerShape(percent = 50)
    Box(
        modifier = modifier
            .clip(shape = capsuleShape)
            .background(color = capsuleColor, shape = capsuleShape)
            .border(width = CapsuleBorderWidth, color = outlineColor, shape = capsuleShape)
            .padding(all = CapsulePadding),
    ) {
        // Painted first, so the icons and the label sit on top of it, matching the stacking order
        // of the reference, where the buttons carry z-index 1 and the label z-index 2.
        Box(
            modifier = Modifier
                .offset { IntOffset((TabSize.toPx() * indicator.value).roundToInt(), 0) }
                .size(TabSize)
                .clip(shape = CircleShape)
                .background(color = accent, shape = CircleShape),
        )

        Row {
            tabs.forEachIndexed { index, tab ->
                Tab(
                    icon = icon(tab),
                    selected = index == selectedIndex,
                    selectedColor = onAccent,
                    idleIconColor = idleIconColor,
                    onClick = { onSelect(index) },
                )
            }
        }

        // A sibling of the row, pinned the way `.n1-lb` is, so it keeps its own place while the
        // icon lifts. Keying it on the selection replays its entrance on every pick, which is what
        // the reference does by remounting the element with a new key.
        if (selectedIndex in tabs.indices) {
            key(selectedIndex) {
                Label(
                    text = label(tabs[selectedIndex]),
                    color = onAccent,
                    modifier = Modifier
                        .offset(x = TabSize * selectedIndex, y = LabelTop)
                        .width(LabelWidth),
                )
            }
        }
    }
}

/**
 * One tab: `54dp` square with its icon centred in it, as `place-items:center` does. Only the icon
 * moves when the tab becomes the selected one.
 */
@Composable
private fun Tab(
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
        label = "springTabIconColor",
    )
    val lift by animateDpAsState(
        targetValue = if (selected) -IconLift else 0.dp,
        animationSpec = tween(durationMillis = ICON_LIFT_MILLIS, easing = OvershootEasing),
        label = "springTabIconLift",
    )

    Box(
        modifier = Modifier
            .size(TabSize)
            .selectable(
                selected = selected,
                interactionSource = interactionSource,
                indication = null,
                role = Role.Tab,
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        TabIcon(
            icon = icon,
            tint = iconColor,
            selected = selected,
            pressed = pressed,
            modifier = Modifier.offset { IntOffset(0, lift.roundToPx()) },
        )
    }
}

/**
 * The icon of a tab: it is traced stroke by stroke and pulses when its tab becomes the selected
 * one, and it shrinks while the tab is held down. All three come from the reference.
 */
@Composable
private fun TabIcon(
    icon: NavIcon,
    tint: Color,
    selected: Boolean,
    pressed: Boolean,
    modifier: Modifier = Modifier,
) {
    TracingNavIcon(
        icon = icon,
        tint = tint,
        selected = selected,
        pressed = pressed,
        modifier = modifier.size(IconSize),
    )
}

/**
 * The label under the icon of the selected tab, entering with the `lb` keyframes of the reference:
 * `opacity 0`, `translateY(8px)` and `scale(.8)` to its final place.
 *
 * The font padding is turned off because that is what the browser does: with the padding Android
 * adds by default, the glyphs of a 10sp type sit lower than the 12dp line the reference measured,
 * and the text runs out of the indicator.
 */
@Composable
private fun Label(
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

private const val POP_START_SCALE = 0.6f
private const val POP_OVERSHOOT_SCALE = 1.25f
private const val POP_START_ROTATION = -14f

/**
 * `translateY(8px)` of the `lb` keyframes, in pixels of the drawing layer.
 */
private const val LABEL_RISE_PX = 8f
private const val LABEL_START_SCALE = 0.8f
