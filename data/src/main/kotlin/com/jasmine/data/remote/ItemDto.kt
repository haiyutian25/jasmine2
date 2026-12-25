package com.jasmine.data.remote

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
data class ItemDto(
    val id: Long,
    val title: String,
    val body: String,
    @SerialName("userId") val userId: Long,
)

@Serializable
data class FavoriteRequest(val favorite: Boolean)
