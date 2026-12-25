package com.jasmine.core.designsystem.floating.nav

import androidx.compose.ui.graphics.Path

/**
 * One tab icon, kept as the separate strokes the reference traces one after another.
 *
 * The reference writes each icon as a group of SVG paths with `pathLength: 1`, and its draw
 * animation walks over them with `:nth-child(2)`, so each path is uncovered on its own and the
 * second one starts a little later. Keeping the strokes apart is what allows that: the roof and the
 * wall of a house are two paths in the reference, and each is traced separately.
 *
 * @property strokes the strokes of the icon, in the order the reference draws them.
 */
class NavIcon(val strokes: List<Path>)
