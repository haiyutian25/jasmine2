package com.jasmine.core.designsystem

import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color

/*
 * 两套色彩来自《圆形扩散明暗切换》原型：文字、卡片、描边、强调色各自成对，
 * 浅色页面的底色仍用原来那抹淡蓝灰，不做替换。
 */

private val LightColors = lightColorScheme(
    // 强调色：按钮、选中态、导航高亮
    primary = Color(0xFF4F46E5),
    onPrimary = Color(0xFFFFFFFF),
    primaryContainer = Color(0xFFEEF0FF),
    onPrimaryContainer = Color(0xFF14151A),
    secondary = Color(0xFF7A7D8C),
    onSecondary = Color(0xFFFFFFFF),
    // 页面底色保持原样（原型里是 #F7F7FA，这里沿用工程既有的淡蓝灰）
    background = Color(0xFFF7F9FE),
    onBackground = Color(0xFF14151A),
    surface = Color(0xFFFFFFFF),
    surfaceContainerLow = Color(0xFFFFFFFF),
    onSurface = Color(0xFF14151A),
    surfaceVariant = Color(0xFFF2F3F7),
    // 次要文字
    onSurfaceVariant = Color(0xFF7A7D8C),
    // 卡片描边
    outlineVariant = Color(0xFFE7E8EE),
)

private val DarkColors = darkColorScheme(
    primary = Color(0xFFA5B4FC),
    onPrimary = Color(0xFF0D0E14),
    primaryContainer = Color(0xFF262938),
    onPrimaryContainer = Color(0xFFECEDF5),
    secondary = Color(0xFF8C90A6),
    onSecondary = Color(0xFF0D0E14),
    background = Color(0xFF0D0E14),
    onBackground = Color(0xFFECEDF5),
    // 卡片比页底亮一档，浮层与页面才分得开
    surface = Color(0xFF171925),
    surfaceContainerLow = Color(0xFF171925),
    onSurface = Color(0xFFECEDF5),
    surfaceVariant = Color(0xFF232635),
    onSurfaceVariant = Color(0xFF8C90A6),
    outlineVariant = Color(0xFF262938),
)

@Composable
fun JasmineTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit,
) {
    val colors = if (darkTheme) DarkColors else LightColors
    MaterialTheme(colorScheme = colors) {
        // 页面底色由主题统一绘制，各页面不再自己上色，换主题时整页一致。
        Box(modifier = Modifier.fillMaxSize().background(colors.background)) {
            content()
        }
    }
}
