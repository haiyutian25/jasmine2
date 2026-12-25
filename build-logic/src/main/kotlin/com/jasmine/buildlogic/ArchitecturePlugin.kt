package com.jasmine.buildlogic

import io.gitlab.arturbosch.detekt.extensions.DetektExtension
import org.gradle.api.Plugin
import org.gradle.api.Project

class ArchitecturePlugin : Plugin<Project> {
    override fun apply(target: Project) {
        with(target) {
            require(this == rootProject) { "jasmine.architecture must be applied only to the root project" }
            val modules = subprojects.filter { module -> module.file("build.gradle.kts").isFile }
            modules.forEach { module ->
                module.pluginManager.apply("io.gitlab.arturbosch.detekt")
                module.extensions.configure(DetektExtension::class.java) {
                    config.setFrom(rootProject.file("config/detekt/detekt.yml"))
                    buildUponDefaultConfig = false
                    allRules = false
                    ignoreFailures = false
                    parallel = true
                    source.setFrom(module.files(
                        "src/main/kotlin",
                        "src/test/kotlin",
                        "src/testFixtures/kotlin",
                        "src/androidTest/kotlin",
                    ))
                }
            }
            tasks.register("architectureCheck") {
                group = "verification"
                description = "Validates ARCH-001..033, Detekt rules and architecture manifests."
                dependsOn(":docs-test:assembleDebug")
                dependsOn(modules.map { module -> module.tasks.named("detekt") })
                notCompatibleWithConfigurationCache(
                    "ARCH verification needs the evaluated project dependency graph",
                )
                doLast { ArchitectureVerifier(project.rootProject).verify() }
            }
            tasks.register("publicApiCheck") {
                group = "verification"
                description = "Checks public source signatures against architecture/public-api.snapshot."
                notCompatibleWithConfigurationCache("Public API verification reads the live project graph")
                doLast { ArchitectureVerifier(project.rootProject).verifyPublicApi() }
            }
            tasks.register("updatePublicApiSnapshot") {
                group = "verification"
                description = "Updates the reviewed public API snapshot; changes require an ADR."
                notCompatibleWithConfigurationCache("Public API snapshot generation reads the live project graph")
                doLast { ArchitectureVerifier(project.rootProject).updatePublicApi() }
            }
        }
    }
}
