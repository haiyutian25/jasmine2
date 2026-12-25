package com.lhzkml.wuziqi

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.jasmine.core.designsystem.JasmineTheme
import com.jasmine.core.designsystem.ThemeRevealHost
import com.jasmine.core.designsystem.particle.ParticleLaunchReel

@Composable
internal fun AppRoot(viewModel: AppViewModel) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val theme by viewModel.theme.collectAsStateWithLifecycle()
    var launchFinished by rememberSaveable { mutableStateOf(false) }
    JasmineTheme(darkTheme = theme.isDark(isSystemInDarkTheme())) {
        // 圆形扩散的容器放在主题里：截图截的是旧配色，圆里透出的是新配色
        ThemeRevealHost {
            Box(Modifier.fillMaxSize()) {
                AppNavigation(state = state, onEvent = viewModel::onEvent)
                // 启动粒子动画盖在应用之上，落地后交还；点击可立刻跳过
                if (!launchFinished) {
                    ParticleLaunchReel(onFinished = { launchFinished = true })
                }
            }
        }
    }
}
