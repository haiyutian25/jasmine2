package com.jasmine.buildlogic

import org.gradle.api.GradleException
import org.gradle.api.Project
import org.gradle.api.artifacts.ProjectDependency
import java.io.File

internal class ArchitectureVerifier(private val root: Project) {
    private val failures = mutableListOf<String>()

    private val allowedMainDependencies = mapOf(
        ":app" to setOf(
            ":feature:home", ":domain", ":data",
            ":core:common", ":core:designsystem", ":core:ui", ":core:logger", ":core:network",
            ":core:database", ":core:datastore", ":core:workmanager",
        ),
        ":domain" to setOf(":core:common"),
        ":data" to setOf(
            ":domain", ":core:common", ":core:network", ":core:database", ":core:datastore",
            ":core:workmanager", ":core:logger",
        ),
        ":feature:home" to featureDependencies(),
        ":core:common" to emptySet(),
        ":core:network" to setOf(":core:common", ":core:logger"),
        ":core:database" to setOf(":core:common", ":core:logger"),
        ":core:datastore" to setOf(":core:common", ":core:logger"),
        ":core:designsystem" to emptySet(),
        ":core:ui" to setOf(":core:common", ":core:designsystem"),
        ":core:logger" to setOf(":core:common"),
        ":core:workmanager" to setOf(":core:common", ":core:logger"),
        ":core:testing" to setOf(":core:common"),
        ":docs-test" to setOf(
            ":feature:home", ":core:common", ":core:ui",
        ),
    )

    fun verify() {
        val graph = verifyModuleGraph()
        verifyPureKotlinModules()
        verifyMainSources()
        verifyManifestAndVersions()
        verifyManifestFiles(graph)
        if (failures.isNotEmpty()) {
            throw GradleException("Architecture verification failed:\n" + failures.joinToString("\n"))
        }
        val report = root.file("build/reports/architecture/architecture-rules.txt")
        report.parentFile.mkdirs()
        report.writeText(buildString {
            appendLine("ARCH-001..ARCH-033: PASSED")
            appendLine("Verified main-source project dependencies: ${graph.values.sumOf { it.size }}")
            appendLine("REV-001..REV-020: enforced through .github/pull_request_template.md")
        })
    }

    fun verifyPublicApi() {
        val snapshot = root.file("architecture/public-api.snapshot")
        val current = publicApiSnapshot()
        if (!snapshot.isFile || snapshot.readText() != current) {
            throw GradleException(
                "REV-014: Public API snapshot mismatch. Review compatibility, then run " +
                    "./gradlew updatePublicApiSnapshot and include the change with an ADR.",
            )
        }
        val report = root.file("build/reports/architecture/public-api.txt")
        report.parentFile.mkdirs()
        report.writeText("REV-014 public API compatibility snapshot: PASSED\n")
    }

    fun updatePublicApi() {
        val snapshot = root.file("architecture/public-api.snapshot")
        snapshot.parentFile.mkdirs()
        snapshot.writeText(publicApiSnapshot())
    }

    private fun publicApiSnapshot(): String = root.subprojects
        .filter { it.file("build.gradle.kts").isFile }
        .sortedBy { it.path }
        .flatMap { project ->
            project.file("src/main/kotlin").walkTopDown()
                .filter { it.isFile && it.extension == "kt" }
                .sortedBy { it.path }
                .flatMap { file ->
                    val relative = file.relativeTo(project.projectDir).invariantSeparatorsPath
                    topLevelDeclarations(file.readText())
                        .filter { it.visibility == null || it.visibility == "public" }
                        .map { declaration -> "${project.path}:$relative: ${declaration.signature}" }
                }
        }
        .joinToString("\n", postfix = "\n")

    private fun verifyModuleGraph(): Map<String, Set<String>> {
        val graph = root.subprojects
            .filter { project -> project.file("build.gradle.kts").isFile }
            .associate { project ->
            val dependencies = listOf("implementation", "api").flatMap { name ->
                project.configurations.findByName(name)?.dependencies.orEmpty()
            }.filterIsInstance<ProjectDependency>().map { it.path }.toSet()
            project.path to dependencies
        }
        expect("ARCH-026", graph.keys == allowedMainDependencies.keys) {
            "Module set differs from modules.yaml: ${graph.keys} vs ${allowedMainDependencies.keys}"
        }
        graph.forEach { (path, dependencies) ->
            val allowed = allowedMainDependencies[path].orEmpty()
            expect("ARCH-001/002/005/006/007/008/028", dependencies == allowed) {
                "$path dependencies=$dependencies, allowed=$allowed"
            }
            expect("ARCH-001", path == ":app" || ":app" !in dependencies) {
                "$path must not depend on :app"
            }
        }
        expect("ARCH-008", !hasCycle(graph)) { "Project dependency graph contains a cycle" }
        return graph
    }

    private fun verifyPureKotlinModules() {
        listOf(":domain", ":core:common").forEach { path ->
            val project = root.project(path)
            expect("ARCH-003/027", project.pluginManager.hasPlugin("org.jetbrains.kotlin.jvm")) {
                "$path must apply the Kotlin JVM plugin"
            }
            expect("ARCH-003/027", !project.pluginManager.hasPlugin("com.android.library")) {
                "$path must not be an Android module"
            }
            val externalGroups = listOf("implementation", "api").flatMap { name ->
                project.configurations.findByName(name)?.dependencies.orEmpty()
            }.filter { it !is ProjectDependency }.map { it.group }.toSet()
            val allowedGroups = setOf("org.jetbrains.kotlin", "org.jetbrains.kotlinx", "javax.inject")
            expect("ARCH-004/027", externalGroups.all { it in allowedGroups }) {
                "$path has non-whitelisted third-party groups: $externalGroups"
            }
        }
    }

    private fun verifyMainSources() {
        val sourceFiles = root.subprojects.flatMap { project ->
            project.file("src/main").walkTopDown().filter { it.isFile && it.extension == "kt" }.toList()
        }
        verifyDirectArtifactDependencies(sourceFiles)
        val appFiles = sourceFiles.inModule("app")
        val viewModels = sourceFiles.filter { it.name.endsWith("ViewModel.kt") }
        val uiStates = sourceFiles.filter { it.name.endsWith("UiState.kt") }
        val reducers = sourceFiles.filter { it.name.endsWith("Reducer.kt") }

        appFiles.forEach { file ->
            expect("ARCH-009", "import com.jasmine.data" !in file.readText()) {
                "App source must not import Data types: ${file.path}"
            }
        }
        viewModels.forEach { file ->
            val text = file.readText()
            val forbidden = listOf(
                "import com.jasmine.data", "import android.content.Context", "import android.view.View",
                "import android.app.Activity", "import androidx.navigation",
            ).filter(text::contains)
            expect("ARCH-010", forbidden.isEmpty()) { "Forbidden ViewModel imports $forbidden in ${file.path}" }
            expect("ARCH-016", !Regex("_uiState\\.value\\s*=").containsMatchIn(text)) {
                "Non-atomic UiState write in ${file.path}"
            }
            expect("ARCH-020", !Regex("val\\s+uiState\\s*:\\s*MutableStateFlow").containsMatchIn(text)) {
                "Mutable UiState exposure in ${file.path}"
            }
        }
        uiStates.forEach { file ->
            val text = file.readText()
            expect("ARCH-011", "data class" in text && !Regex("(?m)^\\s*var\\s+").containsMatchIn(text)) {
                "UiState must be an immutable data class: ${file.path}"
            }
            expect("ARCH-011", !Regex("\\b(Context|Throwable|Dto|Entity|Lambda)\\b").containsMatchIn(text)) {
                "UiState contains a forbidden type: ${file.path}"
            }
        }
        reducers.forEach { file ->
            val text = file.readText()
            expect("ARCH-012", !Regex("kotlinx\\.coroutines|Repository|Logger|System\\.currentTimeMillis|Random\\(")
                .containsMatchIn(text)) { "Reducer must remain pure: ${file.path}" }
        }
        sourceFiles.inModule("feature").forEach { file ->
            val text = file.readText()
            val navigationContract = file.name.endsWith("Navigation.kt")
            val deepLinkContract = file.name.endsWith("DeepLinks.kt")
            topLevelDeclarations(text).filter { it.visibility == null || it.visibility == "public" }.forEach { declaration ->
                val allowed = when {
                    navigationContract && declaration.kind in setOf("class", "object", "interface") ->
                        declaration.name.endsWith("Route")
                    navigationContract && declaration.kind == "fun" ->
                        declaration.name.substringAfterLast('.').let { it.endsWith("Graph") || it.endsWith("Slot") }
                    deepLinkContract -> declaration.name.endsWith("DeepLinks")
                    else -> false
                }
                expect("ARCH-014", allowed) {
                    "Only Route/graph/slot/DeepLinks may be public in a Feature: " +
                        "${file.path} -> ${declaration.kind} ${declaration.name}"
                }
            }
            if (file.infixPath().contains("/domain/")) {
                val imports = Regex("(?m)^import\\s+([^\\s]+)").findAll(text).map { it.groupValues[1] }
                val invalid = imports.any { imported ->
                    imported.startsWith("android.") || imported.startsWith("androidx.") ||
                        imported.startsWith("com.jasmine.feature") || imported.startsWith("com.jasmine.core.ui")
                }
                expect("ARCH-013", !invalid) { "Feature-private Domain purity violation: ${file.path}" }
            }
        }
        sourceFiles.forEach { file ->
            val text = file.readText()
            val relative = file.infixPath()
            expect("ARCH-015", !Regex("\\b(Channel|SharedFlow|EventBus)\\b").containsMatchIn(text)) {
                "Side-channel/event bus detected: $relative"
            }
            val cancellationCatches = Regex(
                "catch\\s*\\([^)]*:\\s*(?:[A-Za-z_][\\w.]*\\.)?CancellationException\\)[^{]*\\{([^}]*)}",
            ).findAll(text)
            expect("ARCH-018", cancellationCatches.all { "throw" in it.groupValues[1] }) {
                "CancellationException must be rethrown: $relative"
            }
            val crossLayer = relative.startsWith("data/") || relative.startsWith("domain/") ||
                file.name.endsWith("ViewModel.kt") || file.name.endsWith("Repository.kt") ||
                file.name.endsWith("UseCase.kt")
            expect("ARCH-018", !crossLayer || "runCatching" !in text) {
                "runCatching must not transport cross-layer errors: $relative"
            }
            val catchesException = Regex("catch\\s*\\([^)]*:\\s*Exception\\)").containsMatchIn(text)
            expect("ARCH-018", !catchesException || ("CancellationException" in text && "throw" in text)) {
                "Broad Exception catch must explicitly rethrow cancellation: $relative"
            }
            expect("ARCH-021", "GlobalScope" !in text) { "GlobalScope detected: $relative" }
            expect("ARCH-022", !Regex("EntryPointAccessors|ServiceLocator|\\.inject\\(\\)").containsMatchIn(text)) {
                "Service locator usage detected: $relative"
            }
            val hardcodedDispatcher = Regex("Dispatchers\\.(IO|Default)").containsMatchIn(text)
            expect("ARCH-017", !hardcodedDispatcher || isAppModule(relative)) {
                "Hardcoded Dispatcher outside :app provider: $relative"
            }
            val createsApplicationScope = Regex("(?<![A-Za-z])CoroutineScope\\(").containsMatchIn(text)
            expect("ARCH-030", !createsApplicationScope || isAppModule(relative)) {
                "Only :app may create the application CoroutineScope: $relative"
            }
        }
        val appError = root.file("core/common/src/main/kotlin/com/jasmine/core/common/AppResult.kt").readText()
        expect("ARCH-019", "Throwable" !in appError) { "AppError/AppResult must not contain Throwable" }
        root.file("core/ui/src/main/kotlin").walkTopDown().filter { it.extension == "kt" }.forEach { file ->
            expect("ARCH-032", !Regex("Business\\(\\s*\"").containsMatchIn(file.readText())) {
                "Feature business-code mapping leaked into :core:ui: ${file.path}"
            }
        }
        val dataSources = sourceFiles.inModule("data").filter {
            it.name.endsWith("DataSource.kt") || it.name == "ItemApi.kt" || it.name == "DemoTokenRefreshHandler.kt"
        }
        dataSources.forEach { file ->
            functionBlocks(file.readText()).filter { block -> ".execute(" in block }.forEach { block ->
                expect("ARCH-023", "safeCall" in block) {
                    "Every DataSource I/O call must be wrapped by safeCall in its own function: ${file.path}"
                }
            }
        }
        val misplacedWorkers = sourceFiles.filter {
            it.name.endsWith("Worker.kt") && !it.infixPath().startsWith("data/")
        }
        expect("ARCH-029", misplacedWorkers.isEmpty()) { "Business Workers outside :data: $misplacedWorkers" }
    }

    private fun verifyDirectArtifactDependencies(sourceFiles: List<File>) {
        val contracts = listOf(
            "androidx.hilt.navigation.compose" to "libs.androidx.hilt.navigation.compose",
            "androidx.hilt.lifecycle.viewmodel.compose" to "libs.androidx.hilt.lifecycle.viewmodel.compose",
        )
        root.subprojects.filter { it.file("build.gradle.kts").isFile }.forEach { project ->
            val buildScript = project.file("build.gradle.kts").readText()
            val projectRoot = project.projectDir.absolutePath.replace('\\', '/')
            val moduleSources = sourceFiles.filter {
                it.absolutePath.replace('\\', '/').startsWith("$projectRoot/")
            }
            contracts.forEach { (packageName, accessor) ->
                val used = moduleSources.any { file ->
                    file.readText().lineSequence().any { line -> line.startsWith("import $packageName") }
                }
                val declared = accessor in buildScript
                expect("ARCH-008", used == declared) {
                    "${project.path}: direct dependency declaration must match imports for $packageName " +
                        "(used=$used, declared=$declared)"
                }
            }
        }
    }

    private fun verifyManifestAndVersions() {
        val manifest = root.file("app/src/main/AndroidManifest.xml").readText()
        expect("ARCH-024", "WorkManagerInitializer" in manifest && "tools:node=\"remove\"" in manifest) {
            "Default WorkManager initializer must be removed"
        }
        expect("ARCH-031", "android:scheme=\"jasmine\"" in manifest && "android:host=\"app\"" in manifest) {
            "Unified deep-link scheme/host entry is missing"
        }
        expect("ARCH-031", "android:path" !in manifest) { "Manifest must not duplicate Feature deep-link paths" }
        val catalog = root.file("gradle/libs.versions.toml").readText()
        expect("ARCH-025", !Regex("(?i)SNAPSHOT|version\\s*=\\s*\"[^\"]*\\+").containsMatchIn(catalog)) {
            "Dynamic or SNAPSHOT dependency version detected"
        }
    }

    private fun verifyManifestFiles(graph: Map<String, Set<String>>) {
        val yaml = root.file("build-logic/architecture/modules.yaml").readText()
        graph.forEach { (path, dependencies) ->
            expect("ARCH-026", "  $path:" in yaml) { "Module missing from modules.yaml: $path" }
            dependencies.forEach { dependency ->
                expect("ARCH-026", dependency in yaml) { "Dependency missing from modules.yaml: $path -> $dependency" }
            }
        }
        listOf("testFixtures", ":domain-testFixtures", ":core:testing").forEach { marker ->
            expect("ARCH-026", marker in yaml) { "Test-source variant missing from modules.yaml: $marker" }
        }
        val snapshotLines = graph.flatMap { (path, dependencies) ->
            dependencies.map { dependency -> "$path -> $dependency" }
        }.sorted().joinToString("\n", postfix = "\n")
        val snapshot = root.file("architecture/dependencies.snapshot")
        expect("ARCH-026", snapshot.isFile && snapshot.readText().trimStart() == snapshotLines) {
            "Dependency snapshot mismatch. Expected:\n$snapshotLines"
        }
        val docsTest = root.project(":docs-test")
        expect("ARCH-033", docsTest.file("src/main/kotlin").walkTopDown().any { it.extension == "kt" }) {
            ":docs-test must compile public reference code"
        }
    }

    private data class TopLevelDeclaration(
        val visibility: String?,
        val kind: String,
        val name: String,
        val signature: String,
    )

    private fun topLevelDeclarations(text: String): List<TopLevelDeclaration> {
        val withoutLeadingAnnotations = text.lines().joinToString("\n") { line ->
            line.replace(Regex("^(?:@[\\w.]+(?:\\([^)]*\\))?\\s+)+"), "")
        }
        val declaration = Regex(
            "(?m)^(?:(public|internal|private)[ \\t]+)?" +
                "(?:(?:data|sealed|enum|annotation|value|const)[ \\t]+)*" +
                "(class|object|interface|fun|typealias|val)[ \\t]+([A-Za-z_][A-Za-z0-9_.]*)",
        )
        return declaration.findAll(withoutLeadingAnnotations).map {
            TopLevelDeclaration(
                it.groupValues[1].ifEmpty { null },
                it.groupValues[2],
                it.groupValues[3],
                declarationHeader(withoutLeadingAnnotations, it.range.first),
            )
        }.toList()
    }

    private fun declarationHeader(text: String, start: Int): String {
        var parentheses = 0
        var index = start
        while (index < text.length) {
            when (text[index]) {
                '(' -> parentheses++
                ')' -> parentheses--
                '{', '=', '\n', '\r' -> if (parentheses == 0) {
                    return text.substring(start, index).replace(Regex("\\s+"), " ").trim()
                }
            }
            index++
        }
        return text.substring(start).replace(Regex("\\s+"), " ").trim()
    }

    private fun functionBlocks(text: String): List<String> = text.split(
        Regex(
            "(?m)(?=^\\s*(?:(?:public|private|internal|protected|override|suspend|inline|operator|infix)\\s+)*fun\\s+)",
        ),
    ).filter { Regex("\\bfun\\s+").containsMatchIn(it) }

    private fun hasCycle(graph: Map<String, Set<String>>): Boolean {
        val visiting = mutableSetOf<String>()
        val visited = mutableSetOf<String>()
        fun visit(node: String): Boolean {
            if (node in visiting) return true
            if (!visited.add(node)) return false
            visiting.add(node)
            graph[node].orEmpty().forEach { if (visit(it)) return true }
            visiting.remove(node)
            return false
        }
        return graph.keys.any(::visit)
    }

    private fun expect(id: String, condition: Boolean, message: () -> String) {
        if (!condition) failures += "$id: ${message()}"
    }

    private fun List<File>.inModule(segment: String) = filter { it.infixPath().startsWith("$segment/") }
    private fun File.infixPath(): String = absolutePath.replace('\\', '/').substringAfter("/src/main/kotlin/")
        .let { suffix ->
            val module = absolutePath.replace('\\', '/').substringAfter(root.rootDir.absolutePath.replace('\\', '/') + "/")
                .substringBefore("/src/main/kotlin/")
            "$module/$suffix"
        }

    private fun featureDependencies() = setOf(
        ":domain", ":core:common", ":core:designsystem", ":core:ui", ":core:logger",
    )

    // 应用包路径可随 applicationId 调整，白名单按模块归属而非固定包名判断
    private fun isAppModule(relative: String) =
        relative.startsWith("app/") && relative.endsWith("/AppModule.kt")
}
