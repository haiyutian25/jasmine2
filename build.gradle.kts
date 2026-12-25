plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.android.library) apply false
    alias(libs.plugins.kotlin.jvm) apply false
    alias(libs.plugins.kotlin.compose) apply false
    alias(libs.plugins.kotlin.serialization) apply false
    alias(libs.plugins.ksp) apply false
    alias(libs.plugins.hilt) apply false
    alias(libs.plugins.detekt) apply false
    id("jasmine.architecture")
}

tasks.register("prCheck") {
    group = "verification"
    description = "PR gate: compilation, unit tests, lint and architecture checks."
    dependsOn("architectureCheck")
    dependsOn(":docs-test:assembleDebug")
    dependsOn(
        ":app:testDebugUnitTest",
        ":app:lintDebug",
        ":data:testDebugUnitTest",
        ":data:lintDebug",
        ":domain:test",
        ":core:common:test",
        ":core:network:testDebugUnitTest",
        ":core:ui:testDebugUnitTest",
        ":core:logger:lintDebug",
        ":core:database:lintDebug",
        ":core:datastore:lintDebug",
        ":core:network:lintDebug",
        ":core:ui:lintDebug",
        ":core:designsystem:lintDebug",
        ":core:workmanager:lintDebug",
        ":feature:home:testDebugUnitTest",
        ":feature:home:lintDebug",
        ":docs-test:testDebugUnitTest",
        ":docs-test:lintDebug",
    )
}

tasks.register("nightlyCheck") {
    group = "verification"
    description = "Nightly host-side gate; device tests run in the emulator CI job."
    dependsOn("prCheck")
}

tasks.register("releaseCheck") {
    group = "verification"
    description = "Release gate: nightly host checks, public API compatibility and public examples."
    dependsOn("nightlyCheck", "publicApiCheck", ":docs-test:assembleDebug")
}
