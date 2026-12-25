plugins {
    `kotlin-dsl`
}

gradlePlugin {
    plugins {
        create("architecture") {
            id = "jasmine.architecture"
            implementationClass = "com.jasmine.buildlogic.ArchitecturePlugin"
        }
        create("androidLibrary") {
            id = "jasmine.android.library"
            implementationClass = "com.jasmine.buildlogic.AndroidLibraryConventionPlugin"
        }
        create("androidApplication") {
            id = "jasmine.android.application"
            implementationClass = "com.jasmine.buildlogic.AndroidApplicationConventionPlugin"
        }
        create("compose") {
            id = "jasmine.compose"
            implementationClass = "com.jasmine.buildlogic.ComposeConventionPlugin"
        }
        create("hilt") {
            id = "jasmine.hilt"
            implementationClass = "com.jasmine.buildlogic.HiltConventionPlugin"
        }
        create("kotlinJvm") {
            id = "jasmine.kotlin.jvm"
            implementationClass = "com.jasmine.buildlogic.KotlinJvmConventionPlugin"
        }
    }
}

dependencies {
    implementation(libs.android.gradle.plugin)
    implementation(libs.kotlin.gradle.plugin)
    implementation(libs.kotlin.compose.gradle.plugin)
    implementation(libs.ksp.gradle.plugin)
    implementation(libs.dagger.hilt.android.gradle.plugin)
    implementation(libs.detekt.gradle.plugin)
}
