plugins {
    id("jasmine.android.library")
    id("jasmine.hilt")
}

dependencies {
    implementation(project(":core:common"))
    implementation(project(":core:logger"))
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.okhttp)
    implementation(libs.kotlinx.serialization.json)
}
