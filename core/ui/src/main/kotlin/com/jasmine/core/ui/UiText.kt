package com.jasmine.core.ui

import android.content.Context
import androidx.annotation.StringRes
import com.jasmine.core.common.AppError

sealed interface UiText {
    data class RawString(val value: String) : UiText
    data class StringResource(@StringRes val id: Int) : UiText
}

fun UiText.asString(context: Context): String = when (this) {
    is UiText.RawString -> value
    is UiText.StringResource -> context.getString(id)
}

fun AppError.toGeneralUiText(): UiText? = when (this) {
    is AppError.Network -> UiText.StringResource(R.string.error_network)
    is AppError.Authentication -> UiText.StringResource(R.string.error_authentication)
    is AppError.Permission -> UiText.StringResource(R.string.error_permission)
    AppError.Database -> UiText.StringResource(R.string.error_database)
    AppError.Unknown -> UiText.StringResource(R.string.error_unknown)
    is AppError.Business, is AppError.Validation -> null
}
