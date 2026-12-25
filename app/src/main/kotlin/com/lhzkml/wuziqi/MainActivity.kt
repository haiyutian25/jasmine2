package com.lhzkml.wuziqi

import android.content.Intent
import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.appcompat.app.AppCompatActivity
import dagger.hilt.android.AndroidEntryPoint

/**
 * 单 Activity 入口：直接进入棋盘。
 *
 * 原壳的粒子启动动画（ParticleLaunchReel）会盖住棋盘约 4 秒，期间的点按只会用于跳过动画，
 * 造成“打开后点棋盘没反应”；对局应用不需要这段品牌动画，这里直接移除。
 */
@AndroidEntryPoint
class MainActivity : AppCompatActivity() {
    private val appViewModel: AppViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent { AppRoot(appViewModel) }
        dispatchDeepLink(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        dispatchDeepLink(intent)
    }

    private fun dispatchDeepLink(intent: Intent) {
        intent.dataString?.let { appViewModel.onEvent(AppUiEvent.DeepLinkReceived(it)) }
    }
}
