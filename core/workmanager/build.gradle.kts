plugins {
    id("jasmine.android.library")
    id("jasmine.hilt")
}

dependencies {
    implementation(project(":core:common"))
    implementation(project(":core:logger"))
    implementation(libs.androidx.work.runtime.ktx)
    implementation(libs.androidx.hilt.work)
}
