// The coordinates below are the path data of the reference, which draws its tabs on a 24-unit
// grid: the numbers are the drawing itself, not values of our own.
@file:Suppress("MagicNumber")

package com.jasmine.core.designsystem.floating.nav

import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Path

/**
 * The icons of the tabs, taken from the reference one stroke at a time.
 *
 * The reference writes each icon as a fragment of SVG, and the group of paths inside it is what the
 * draw animation walks over with `:nth-child(2)`, so the split between strokes is part of the
 * design rather than an implementation detail: a house is a roof and a wall, a search is a circle
 * and a handle, and each is traced on its own.
 */
object NavIcons {

    /**
     * The house of the home tab: `M3 11l9-8 9 8` and then `M5 10v10h14V10`.
     */
    val Home: NavIcon by lazy {
        NavIcon(
            strokes = listOf(
                Path().apply {
                    moveTo(3f, 11f)
                    lineTo(12f, 3f)
                    lineTo(21f, 11f)
                },
                Path().apply {
                    moveTo(5f, 10f)
                    lineTo(5f, 20f)
                    lineTo(19f, 20f)
                    lineTo(19f, 10f)
                },
            ),
        )
    }

    /**
     * The orders tab, drawn as a list: three lines with a bullet at the head of each.
     *
     * The reference has no icon for this destination, so it follows the grid, the stroke weight and
     * the round joins of the ones it does have, and is split into strokes the same way.
     */
    val Orders: NavIcon by lazy {
        NavIcon(
            strokes = listOf(
                Path().apply {
                    moveTo(8f, 6f)
                    lineTo(21f, 6f)
                },
                Path().apply {
                    moveTo(8f, 12f)
                    lineTo(21f, 12f)
                },
                Path().apply {
                    moveTo(8f, 18f)
                    lineTo(21f, 18f)
                },
                Path().apply {
                    moveTo(3.5f, 6f)
                    lineTo(3.5f, 6f)
                },
                Path().apply {
                    moveTo(3.5f, 12f)
                    lineTo(3.5f, 12f)
                },
                Path().apply {
                    moveTo(3.5f, 18f)
                    lineTo(3.5f, 18f)
                },
            ),
        )
    }

    /**
     * The person of the profile tab: `circle(12,8,r4)` and then `M4 21c0-4 4-6 8-6s8 2 8 6`.
     *
     * The `s` command of the reference is the smooth cubic that reflects the previous control
     * point, which is what the two `cubicTo` calls below also do: the first one ends at the middle
     * of the shoulders and the second continues from it to the other side.
     */
    val Profile: NavIcon by lazy {
        NavIcon(
            strokes = listOf(
                Path().apply {
                    addOval(Rect(left = 8f, top = 4f, right = 16f, bottom = 12f))
                },
                Path().apply {
                    moveTo(4f, 21f)
                    cubicTo(4f, 17f, 8f, 15f, 12f, 15f)
                    cubicTo(16f, 15f, 20f, 17f, 20f, 21f)
                },
            ),
        )
    }
}
