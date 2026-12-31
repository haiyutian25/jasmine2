package com.jasmine.data.linux

import java.io.ByteArrayOutputStream
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class LinuxRuntimeTest {
    @Test
    fun archivePathsMustStayInsideTheStagingDirectory() {
        val root = File("staging")
        assertEquals(File(root, "bin/sh"), AlpineInstaller.safeChild(root, "bin/sh"))
        for (invalid in listOf("", "..", "/outside", "etc/../outside", "./file", "bin//file")) {
            assertThrows(IllegalArgumentException::class.java) { AlpineInstaller.safeChild(root, invalid) }
        }
    }

    @Test
    fun outputAtTheLimitIsIntactAndLargerPipesAreDrainedCompletely() {
        val limit = 32 * 1024
        for (size in listOf(0, 7, limit, limit + 1, 2_000_000)) {
            val input = ByteArray(size) { 'x'.code.toByte() }.inputStream()
            val output = ByteArrayOutputStream()
            ProotRunner.drain(input, output)
            val suffix = if (size > limit) "\n[output truncated at 32 KiB]" else ""
            assertEquals("x".repeat(minOf(limit, size)) + suffix, output.toString("UTF-8"))
            assertEquals(0, input.available())
        }
    }
}
