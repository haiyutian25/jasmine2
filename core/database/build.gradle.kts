plugins {
    id("jasmine.android.library")
    id("jasmine.hilt")
}

dependencies {
    implementation(project(":core:common"))
    implementation(project(":core:logger"))
    implementation(libs.androidx.room.runtime)
    implementation(libs.androidx.room.ktx)
}
