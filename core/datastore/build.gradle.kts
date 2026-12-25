plugins {
    id("jasmine.android.library")
    id("jasmine.hilt")
}

dependencies {
    implementation(project(":core:common"))
    implementation(project(":core:logger"))
    implementation(libs.androidx.datastore.preferences)
    implementation(libs.kotlinx.coroutines.android)
}
