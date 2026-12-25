package com.jasmine.domain.model

data class Item(
    val id: Long,
    val title: String,
    val body: String,
    val isFavorite: Boolean,
)
