package com.jasmine.core.designsystem.floating

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue

/**
 * 悬浮操作栏的展示状态。只描述「是否可见」，不承载任何业务状态。
 */
@Stable
class FloatingTopBarState(initiallyVisible: Boolean = true) {
    var visible by mutableStateOf(initiallyVisible)
}

@Composable
fun rememberFloatingTopBarState(initiallyVisible: Boolean = true): FloatingTopBarState =
    remember(initiallyVisible) { FloatingTopBarState(initiallyVisible) }
