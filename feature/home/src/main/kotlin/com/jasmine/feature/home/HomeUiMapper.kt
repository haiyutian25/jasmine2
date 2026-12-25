package com.jasmine.feature.home

import com.jasmine.core.common.AppError
import com.jasmine.core.ui.UiText
import com.jasmine.core.ui.toGeneralUiText

internal fun AppError.toHomeUiText(): UiText = when (this) {
    is AppError.Business -> when (code) {
        // 更新链路的失败要说明白「该重试还是该换网络」，别笼统说未知错误
        "UPDATE_INTEGRITY" -> UiText.RawString(message ?: "安装包校验失败，请重新下载")
        "UPDATE_STORAGE" -> UiText.RawString(message ?: "无法保存安装包，请清理存储空间后重试")
        "UPDATE_APK_MISSING" -> UiText.RawString("这条发布没有附带安装包，请到发布页下载")
        else -> UiText.RawString(message ?: "请求失败：$code")
    }
    is AppError.Validation -> UiText.RawString(
        violations.joinToString("；") { violation ->
            violation.message ?: "${violation.field}: ${violation.code}"
        },
    )
    else -> toGeneralUiText() ?: UiText.RawString("操作暂时不可用")
}
