package com.jasmine.data.linux

import com.jasmine.domain.repository.LinuxResult
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.InputStream
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

internal class ProotRunner(private val libs: File, private val root: File, private val temp: File) {
    fun run(command: String, cancelled: () -> Boolean): LinuxResult {
        require(command.isNotBlank() && '\u0000' !in command && command.toByteArray().size <= 4096)
        check(temp.isDirectory || temp.mkdirs())
        val args = listOf(
            File(libs, "libproot.so").path, "--kill-on-exit", "--link2symlink", "-0",
            "--rootfs=$root", "--cwd=/root",
            "-b", "/dev/null", "-b", "/dev/zero", "-b", "/dev/urandom",
            "-b", "/dev/urandom:/dev/random", "-b", "/proc",
            "-b", "$temp/resolv.conf:/etc/resolv.conf!",
            "/usr/bin/env", "-i", "HOME=/root", "USER=root", "LANG=C.UTF-8",
            "PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
            "TMPDIR=/tmp", "TERM=dumb", "SHELL=/bin/sh", "/bin/sh", "-c", command,
        )
        val builder = ProcessBuilder(args).directory(root).redirectErrorStream(true)
        builder.environment().apply {
            clear()
            put("LD_LIBRARY_PATH", libs.path)
            put("PROOT_LOADER", File(libs, "libproot-loader.so").path)
            put("PROOT_TMP_DIR", temp.path)
            put("PROOT_L2S_DIR", File(root, "root/.l2s").apply { mkdirs() }.path)
            // Older Android kernels report syscall stops in an order PRoot cannot trace reliably.
            val kernel = android.system.Os.uname().release
            if (kernel.startsWith("3.18.") || kernel.startsWith("4.4.")) put("PROOT_NO_SECCOMP", "1")
        }
        if (cancelled()) return LinuxResult(130, "Cancelled")
        return collect(builder.start(), cancelled)
    }

    private fun collect(process: Process, cancelled: () -> Boolean): LinuxResult {
        val deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(45)
        val output = ByteArrayOutputStream()
        val reader = thread(name = "jasmine-linux-output", isDaemon = true) {
            try {
                process.inputStream.use { drain(it, output) }
            } catch (_: java.io.IOException) {
                // The pipe closes when the process is cancelled.
            }
        }
        try {
            process.outputStream.close()
            while (!process.waitFor(100, TimeUnit.MILLISECONDS)) {
                if (cancelled()) return LinuxResult(130, "Cancelled")
                if (System.nanoTime() >= deadline) return LinuxResult(124, "Timed out (45 s)")
            }
            reader.join(1000)
            return LinuxResult(process.exitValue(), output.toString(Charsets.UTF_8.name()))
        } finally {
            if (process.isAlive) {
                process.destroy()
                if (!process.waitFor(500, TimeUnit.MILLISECONDS)) process.destroyForcibly()
            }
            process.inputStream.close()
        }
    }

    companion object {
        private const val MAX_BYTES = 32 * 1024

        /** Continue draining after the display cap so a full pipe cannot block the guest. */
        internal fun drain(input: InputStream, output: ByteArrayOutputStream) {
            val buffer = ByteArray(8192)
            var left = MAX_BYTES
            var truncated = false
            while (true) {
                val count = input.read(buffer)
                if (count < 0) break
                if (count > left) truncated = true
                val take = minOf(left, count)
                if (take > 0) output.write(buffer, 0, take)
                left -= take
            }
            if (truncated) output.write("\n[output truncated at 32 KiB]".toByteArray())
        }
    }
}
