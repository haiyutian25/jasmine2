plugins {
    id("jasmine.kotlin.jvm")
    `java-test-fixtures`
}

dependencies {
    implementation(project(":core:common"))
    implementation(libs.kotlinx.coroutines.core)
    implementation(libs.javax.inject)
    testImplementation(libs.turbine)
    testFixturesImplementation(project(":core:common"))
    testFixturesImplementation(libs.kotlinx.coroutines.core)
}
