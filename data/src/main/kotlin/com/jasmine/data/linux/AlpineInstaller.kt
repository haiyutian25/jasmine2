package com.jasmine.data.linux

import android.system.Os
import java.io.File
import java.io.InputStream
import java.util.zip.ZipInputStream

/** Only used with signed APK assets. No external archives are accepted. */
internal object AlpineInstaller {
    fun install(input: InputStream, destination: File) {
        val parent = checkNotNull(destination.parentFile)
        check(parent.isDirectory || parent.mkdirs())
        val staging = File(parent, "install-${java.util.UUID.randomUUID()}")
        check(staging.mkdir())
        try {
            extract(input, staging)
            check(File(staging, "bin/busybox").canExecute())
            check(File(staging, "sbin/apk").canExecute())
            check(File(staging, "etc/alpine-release").readText().trim() == "3.25.1")
            check(!destination.exists() && staging.renameTo(destination))
        } finally {
            // Never follow guest symlinks during cleanup.
            if (staging.isDirectory) eraseStaging(staging)
        }
    }

    private fun eraseStaging(file: File) {
        if (!java.nio.file.Files.isSymbolicLink(file.toPath())) {
            file.listFiles()?.forEach(::eraseStaging)
        }
        file.delete()
    }

    private fun extract(source: InputStream, root: File) {
        val links = mutableListOf<Pair<File, String>>()
        ZipInputStream(source.buffered()).use { zip ->
            while (true) {
                val entry = zip.nextEntry ?: break
                if (entry.name == "links") {
                    zip.bufferedReader().forEachLine { line ->
                        val file = safeChild(root, line.substringBefore('\t'))
                        val target = line.substringAfter('\t')
                        require(!File(target).isAbsolute)
                        require(File(file.parentFile, target).canonicalPath.startsWith(root.canonicalPath + "/"))
                        links += file to target
                    }
                    break
                }
                val type = entry.name.substringBefore('/')
                require(type == "f" || type == "x" || type == "d")
                val file = safeChild(root, entry.name.substringAfter('/').trimEnd('/'))
                if (type == "d") {
                    check(file.isDirectory || file.mkdirs())
                } else {
                    file.parentFile?.mkdirs()
                    check(file.createNewFile())
                    file.outputStream().use { zip.copyTo(it) }
                    if (type == "x") check(file.setExecutable(true, true))
                }
            }
        }
        check(links.isNotEmpty())
        links.forEach { (file, target) -> Os.symlink(target, file.absolutePath) }
    }

    internal fun safeChild(root: File, name: String): File {
        require(name.split('/').none { it.isEmpty() || it == "." || it == ".." })
        return File(root, name)
    }
}
