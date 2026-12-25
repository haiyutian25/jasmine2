pluginManagement {
    includeBuild("build-logic")
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = "Jasmine"

include(
    ":app",
    ":domain",
    ":data",
    ":core:common",
    ":core:network",
    ":core:database",
    ":core:datastore",
    ":core:designsystem",
    ":core:ui",
    ":core:logger",
    ":core:workmanager",
    ":core:testing",
    ":feature:home",
    ":docs-test",
)
