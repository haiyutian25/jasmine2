plugins {
    id("jasmine.android.library")
    id("jasmine.hilt")
}

dependencies {
    implementation(project(":core:common"))
    implementation("com.tencent.bqlog:android:2.+")
}
