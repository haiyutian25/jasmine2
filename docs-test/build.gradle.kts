plugins {
    id("jasmine.android.library")
    id("jasmine.compose")
}

dependencies {
    implementation(project(":feature:home"))
    implementation(project(":core:common"))
    implementation(project(":core:ui"))
    implementation(libs.androidx.navigation.compose)
    implementation(libs.kotlinx.coroutines.core)
    testImplementation(project(":core:testing"))
    testImplementation(libs.turbine)
}
