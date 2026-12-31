package com.jasmine.data.linux

import android.content.Context
import android.net.ConnectivityManager
import android.os.Build
import com.jasmine.core.common.IoDispatcher
import com.jasmine.domain.repository.LinuxRepository
import com.jasmine.domain.repository.LinuxResult
import com.jasmine.domain.repository.LinuxStatus
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.File
import java.util.concurrent.locks.ReentrantLock
import javax.inject.Inject
import javax.inject.Singleton
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext

@Singleton
class LinuxEnvironment @Inject constructor(
    @ApplicationContext private val context: Context,
    @IoDispatcher private val io: CoroutineDispatcher,
) : LinuxRepository {
    private val base by lazy { File(context.noBackupFilesDir, "linux") }
    private val root by lazy { File(base, "alpine-3.25") }
    private val flag by lazy { File(base, "allow-chat") }
    private val abi by lazy { Build.SUPPORTED_64_BIT_ABIS.first { it == "arm64-v8a" || it == "x86_64" } }
    private val libs by lazy { File(context.applicationInfo.nativeLibraryDir) }
    private val gate = ReentrantLock()
    private val installed get() = File(base, "ready").isFile && File(root, "bin/busybox").canExecute()
    internal val enabled get() = flag.isFile && installed

    override suspend fun status(): LinuxStatus = withContext(io) { LinuxStatus(abi, installed, enabled) }

    override suspend fun install(): LinuxResult = withContext(io) {
        exclusive {
            if (!root.exists()) {
                check(File(libs, "libproot.so").canExecute() && File(libs, "libproot-loader.so").canExecute())
                context.assets.open("linux/$abi.zip").use { AlpineInstaller.install(it, root) }
            }
            val result = launch("cat /etc/alpine-release && apk --version && pwd") { !isActive }
            if (result.exitCode == 0) check(File(base, "ready").let { it.exists() || it.createNewFile() })
            result
        }
    }

    override suspend fun enableForChat(enabled: Boolean) {
        withContext(io) {
            if (enabled) {
                check(installed && File(base, "ready").isFile)
                check(flag.isFile || flag.createNewFile())
            } else {
                check(!flag.exists() || flag.delete())
            }
        }
    }

    override suspend fun run(command: String): LinuxResult = withContext(io) {
        exclusive { launch(command) { !isActive } }
    }

    internal fun runForChat(command: String, cancelled: () -> Boolean): LinuxResult = exclusive {
        if (!enabled || cancelled()) return@exclusive LinuxResult(126, "Linux access disabled")
        launch(command) { !enabled || cancelled() }
    }

    private fun exclusive(block: () -> LinuxResult): LinuxResult {
        if (!gate.tryLock()) return LinuxResult(125, "Linux is busy")
        return try {
            block()
        } finally {
            gate.unlock()
        }
    }

    private fun launch(command: String, cancelled: () -> Boolean): LinuxResult {
        check(File(root, "bin/busybox").canExecute())
        val temp = File(base, "tmp")
        check(temp.isDirectory || temp.mkdirs())
        val network = context.getSystemService(ConnectivityManager::class.java)
        val dns = network?.activeNetwork?.let { network.getLinkProperties(it) }?.dnsServers.orEmpty()
            .mapNotNull { it.hostAddress?.substringBefore('%') }
        File(temp, "resolv.conf").writeText(dns.take(3).joinToString("") { "nameserver $it\n" })
        return ProotRunner(libs, root, temp).run(command, cancelled)
    }
}
