plugins {
    id("jasmine.android.library")
    id("jasmine.compose")
}

dependencies {
    implementation(project(":core:common"))
    implementation(project(":core:designsystem"))
}
