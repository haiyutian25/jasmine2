plugins {
    id("jasmine.kotlin.jvm")
}

dependencies {
    implementation(project(":core:common"))
    implementation(libs.junit)
    implementation(libs.kotlinx.coroutines.test)
}
