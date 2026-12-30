package com.jasmine.feature.home

import android.content.Context
import android.util.Xml
import androidx.compose.foundation.Image
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import org.xmlpull.v1.XmlPullParser

/**
 * 读取 app/src/main/assets 下的 SVG 图标资产并转成 Compose ImageVector。
 *
 * 只覆盖聊天图标用到的 SVG 子集：path(d)、rect、circle，统一 24x24 视口、
 * 2 宽圆角描边；带 fill="#..." 的元素按实心处理（如停止方块）。
 */
internal object SvgAssetIcons {
    private val cache = mutableMapOf<String, ImageVector>()

    fun icon(context: Context, name: String): ImageVector = synchronized(cache) {
        cache.getOrPut(name) { runCatching { build(context, name) }.getOrElse { emptyIcon() } }
    }

    private fun emptyIcon(): ImageVector = ImageVector.Builder(
        defaultWidth = 24.dp,
        defaultHeight = 24.dp,
        viewportWidth = 24f,
        viewportHeight = 24f,
    ).build()

    private fun build(context: Context, name: String): ImageVector {
        val builder = ImageVector.Builder(
            defaultWidth = 24.dp,
            defaultHeight = 24.dp,
            viewportWidth = 24f,
            viewportHeight = 24f,
        )
        context.assets.open("$name.svg").use { input ->
            val parser = Xml.newPullParser().apply { setInput(input, "UTF-8") }
            var event = parser.eventType
            while (event != XmlPullParser.END_DOCUMENT) {
                if (event == XmlPullParser.START_TAG) {
                    val tag = parser.name.substringAfter(':')
                    val pathData = when (tag) {
                        "path" -> parser.getAttributeValue(null, "d")
                        "rect" -> rectPath(parser)
                        "circle" -> circlePath(parser)
                        else -> null
                    }
                    if (!pathData.isNullOrBlank()) {
                        val fill = parser.getAttributeValue(null, "fill")
                        val filled = fill != null && fill.lowercase() != "none"
                        builder.addPath(
                            pathData = PathParser().parsePathString(pathData).toNodes(),
                            fill = if (filled) SolidColor(Color.Black) else null,
                            stroke = SolidColor(Color.Black),
                            strokeLineWidth = 2f,
                            strokeLineCap = StrokeCap.Round,
                            strokeLineJoin = StrokeJoin.Round,
                        )
                    }
                }
                event = parser.next()
            }
        }
        return builder.build()
    }

    private fun rectPath(parser: XmlPullParser): String {
        val x = parser.attr("x")
        val y = parser.attr("y")
        val w = parser.attr("width")
        val h = parser.attr("height")
        val rx = parser.attr("rx")
        if (rx <= 0f) {
            return "M $x $y h $w v $h h ${-w} z"
        }
        val innerW = w - 2 * rx
        val innerH = h - 2 * rx
        return "M ${x + rx} $y h $innerW a $rx $rx 0 0 1 $rx $rx v $innerH " +
            "a $rx $rx 0 0 1 ${-rx} $rx h ${-innerW} a $rx $rx 0 0 1 ${-rx} ${-rx} " +
            "v ${-innerH} a $rx $rx 0 0 1 $rx ${-rx} z"
    }

    private fun circlePath(parser: XmlPullParser): String {
        val cx = parser.attr("cx")
        val cy = parser.attr("cy")
        val r = parser.attr("r")
        return "M ${cx - r} $cy a $r $r 0 1 0 ${2 * r} 0 a $r $r 0 1 0 ${-2 * r} 0 z"
    }

    private fun XmlPullParser.attr(name: String): Float =
        getAttributeValue(null, name)?.toFloatOrNull() ?: 0f
}

@Composable
internal fun AssetIcon(
    name: String,
    tint: Color,
    modifier: Modifier = Modifier,
    contentDescription: String? = null,
) {
    val context = LocalContext.current
    val vector = remember(name) { SvgAssetIcons.icon(context, name) }
    Image(
        imageVector = vector,
        contentDescription = contentDescription,
        modifier = modifier,
        colorFilter = ColorFilter.tint(tint),
        contentScale = ContentScale.Fit,
    )
}
