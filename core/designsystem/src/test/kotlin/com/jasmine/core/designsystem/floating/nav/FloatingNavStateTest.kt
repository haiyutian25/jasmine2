package com.jasmine.core.designsystem.floating.nav

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

private fun measured(
    maxInsetPx: Float = 300f,
    maxRisePx: Float = 500f,
    startRisePx: Float = 225f,
    tapSlopPx: Float = 24f,
): FloatingNavMetrics = FloatingNavMetrics(
    edgePx = 48f,
    startRisePx = startRisePx,
    maxInsetPx = maxInsetPx,
    maxRisePx = maxRisePx,
    tapSlopPx = tapSlopPx,
    measured = true,
)

class FloatingNavStateTest {

    private fun state(): FloatingNavState = FloatingNavState(metrics = measured())

    @Test
    fun `before moving it stands at the start rise against the end edge`() {
        val state = state()
        assertEquals(0f, state.restingInsetPx, 0f)
        assertEquals(225f, state.shownRisePx, 0f)
    }

    @Test
    fun `dragging follows the finger and clamps to the room it has`() {
        val dragged = state().dragged(dxPx = -400f, dyPx = -900f)
        assertTrue(dragged.dragging)
        assertTrue(dragged.moved)
        assertEquals(300f, dragged.shownInsetPx, 0f)
        assertEquals(500f, dragged.shownRisePx, 0f)

        val draggedBack = state().dragged(dxPx = 400f, dyPx = 900f)
        assertEquals(0f, draggedBack.shownInsetPx, 0f)
        assertEquals(0f, draggedBack.shownRisePx, 0f)
    }

    @Test
    fun `a release in the far half snaps away and the snap is stored`() {
        val released = state().dragged(dxPx = -10f, dyPx = 0f).released(moved = true)
        assertFalse(released.dragging)
        // 落在右半（inset 10px < 中点 150px）→ 贴回右侧
        assertEquals(0f, released.shownInsetPx, 0f)
        assertEquals(0f, released.insetPx, 0f)
    }

    @Test
    fun `a release past the midpoint snaps to the far edge and the next press starts there`() {
        val released = state().dragged(dxPx = -250f, dyPx = 0f).released(moved = true)
        assertEquals(300f, released.shownInsetPx, 0f)
        assertEquals(300f, released.insetPx, 0f)

        // 再按一下（没有新的移动）时，起点必须是吸附后的位置，而不是手指离开的位置
        val nextPress = released.dragged(dxPx = 0f, dyPx = 0f)
        assertEquals(300f, nextPress.shownInsetPx, 0f)
    }

    @Test
    fun `a release that never moved keeps the stored place`() {
        val moved = state().dragged(dxPx = -250f, dyPx = 0f).released(moved = true)
        val tapped = moved.released(moved = false)
        assertEquals(300f, tapped.insetPx, 0f)
        assertEquals(300f, tapped.shownInsetPx, 0f)
    }

    @Test
    fun `a tap needs no movement, a measured slot and a short travel`() {
        val state = state()
        assertTrue(state.isTap(moved = false, travelledPx = 10f))
        assertFalse(state.isTap(moved = true, travelledPx = 0f))
        assertFalse(state.isTap(moved = false, travelledPx = 40f))
        assertFalse(
            "未测量前没有可用的点击阈值",
            FloatingNavState().isTap(moved = false, travelledPx = 0f),
        )
    }

    @Test
    fun `open and fold only change whether the bar is shown`() {
        val state = state()
        assertTrue(state.open().expanded)
        assertFalse(state.open().fold().expanded)
        assertEquals(225f, state.open().shownRisePx, 0f)
    }
}
