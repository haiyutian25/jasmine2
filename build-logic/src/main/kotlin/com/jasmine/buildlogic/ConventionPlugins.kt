package com.jasmine.buildlogic

import com.android.build.api.dsl.ApplicationExtension
import com.android.build.api.dsl.LibraryExtension
import org.gradle.api.JavaVersion
import org.gradle.api.Plugin
import org.gradle.api.Project
import org.gradle.api.artifacts.VersionCatalog
import org.gradle.api.artifacts.VersionCatalogsExtension
import org.gradle.api.plugins.JavaPluginExtension
import org.jetbrains.kotlin.gradle.dsl.JvmTarget
import org.jetbrains.kotlin.gradle.tasks.KotlinJvmCompile

internal val Project.catalog: VersionCatalog
    get() = extensions.getByType(VersionCatalogsExtension::class.java).named("libs")

internal fun Project.library(alias: String) = catalog.findLibrary(alias).get()
internal fun Project.bundle(alias: String) = catalog.findBundle(alias).get()

internal fun Project.configureKotlinTarget() {
    tasks.withType(KotlinJvmCompile::class.java).configureEach {
        compilerOptions.jvmTarget.set(JvmTarget.JVM_17)
    }
}

internal fun Project.addAndroidTestDependencies() {
    dependencies.add("implementation", library("androidx-core-ktx"))
    dependencies.add("testImplementation", library("junit"))
    dependencies.add("testImplementation", library("kotlinx-coroutines-test"))
    dependencies.add("androidTestImplementation", bundle("android-test"))
}

internal fun Project.addComposeUnitTestDependencies() {
    dependencies.add("testImplementation", library("robolectric"))
    dependencies.add("testImplementation", library("androidx-compose-ui-test-junit4"))
    dependencies.add("testImplementation", library("androidx-activity-compose"))
    dependencies.add("testImplementation", library("androidx-lifecycle-runtime-testing"))
    dependencies.add("debugImplementation", library("androidx-compose-ui-test-manifest"))
    tasks.withType(org.gradle.api.tasks.testing.Test::class.java).configureEach {
        systemProperty("robolectric.logging", "stdout")
    }
}

internal fun Project.configureTestExecution() {
    tasks.withType(org.gradle.api.tasks.testing.Test::class.java).configureEach {
        maxParallelForks = 1
        maxHeapSize = "512m"
    }
}

internal fun Project.relaxEmptyTestGuard() {
    val hasTestSources = listOf("src/test", "src/androidTest").any { source ->
        file(source).walkTopDown().any { it.isFile && it.extension in setOf("kt", "java") }
    }
    if (hasTestSources) return
    tasks.withType(org.gradle.api.tasks.testing.Test::class.java).configureEach {
        failOnNoDiscoveredTests.set(false)
    }
}

class AndroidLibraryConventionPlugin : Plugin<Project> {
    override fun apply(target: Project) = with(target) {
        pluginManager.apply("com.android.library")
        extensions.configure(LibraryExtension::class.java) {
            namespace = "com.jasmine" + project.path.replace(':', '.').replace('-', '.')
            compileSdk {
                version = release(37) { minorApiLevel = 2 }
            }
            defaultConfig {
                minSdk = 26
                testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
            }
            compileOptions {
                sourceCompatibility = JavaVersion.VERSION_17
                targetCompatibility = JavaVersion.VERSION_17
            }
            testOptions {
                unitTests { isIncludeAndroidResources = true }
            }
            lint {
                abortOnError = true
                warningsAsErrors = true
            }
        }
        configureKotlinTarget()
        addAndroidTestDependencies()
        configureTestExecution()
        relaxEmptyTestGuard()
    }
}

class AndroidApplicationConventionPlugin : Plugin<Project> {
    override fun apply(target: Project) = with(target) {
        pluginManager.apply("com.android.application")
        extensions.configure(ApplicationExtension::class.java) {
            compileSdk {
                version = release(37) { minorApiLevel = 2 }
            }
            defaultConfig {
                minSdk = 26
                targetSdk = 37
                testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
            }
            buildTypes {
                getByName("release") {
                    isMinifyEnabled = false
                    proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
                }
            }
            compileOptions {
                sourceCompatibility = JavaVersion.VERSION_17
                targetCompatibility = JavaVersion.VERSION_17
            }
            testOptions {
                unitTests { isIncludeAndroidResources = true }
            }
            lint {
                abortOnError = true
                warningsAsErrors = true
            }
        }
        configureKotlinTarget()
        addAndroidTestDependencies()
        configureTestExecution()
        relaxEmptyTestGuard()
    }
}

class ComposeConventionPlugin : Plugin<Project> {
    override fun apply(target: Project) = with(target) {
        pluginManager.apply("org.jetbrains.kotlin.plugin.compose")
        extensions.findByType(LibraryExtension::class.java)?.let { it.buildFeatures.compose = true }
        extensions.findByType(ApplicationExtension::class.java)?.let { it.buildFeatures.compose = true }
        val bom = dependencies.platform(library("androidx-compose-bom"))
        dependencies.add("implementation", bom)
        dependencies.add("androidTestImplementation", dependencies.platform(library("androidx-compose-bom")))
        dependencies.add("implementation", bundle("compose"))
        dependencies.add("implementation", library("androidx-lifecycle-runtime-compose"))
        dependencies.add("debugImplementation", library("androidx-compose-ui-tooling"))
        dependencies.add("debugImplementation", library("androidx-compose-ui-test-manifest"))
        dependencies.add("androidTestImplementation", library("androidx-compose-ui-test-junit4"))
        addComposeUnitTestDependencies()
        Unit
    }
}

class HiltConventionPlugin : Plugin<Project> {
    override fun apply(target: Project) = with(target) {
        pluginManager.apply("com.google.devtools.ksp")
        pluginManager.apply("com.google.dagger.hilt.android")
        dependencies.add("implementation", library("dagger-hilt-android"))
        dependencies.add("ksp", library("dagger-hilt-compiler"))
        Unit
    }
}

class KotlinJvmConventionPlugin : Plugin<Project> {
    override fun apply(target: Project) = with(target) {
        pluginManager.apply("org.jetbrains.kotlin.jvm")
        extensions.configure(JavaPluginExtension::class.java) {
            toolchain.languageVersion.set(org.gradle.jvm.toolchain.JavaLanguageVersion.of(17))
        }
        configureKotlinTarget()
        dependencies.add("testImplementation", library("junit"))
        dependencies.add("testImplementation", library("kotlinx-coroutines-test"))
        configureTestExecution()
        relaxEmptyTestGuard()
        Unit
    }
}
