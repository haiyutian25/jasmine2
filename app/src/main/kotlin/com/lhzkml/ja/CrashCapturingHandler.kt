package com.lhzkml.ja

import android.os.Process
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.system.exitProcess

/**
 * 未捕获异常处理器：先同步采集崩溃记录并刷日志，再交回系统默认处理器走正常崩溃流程。
 *
 * 采集过程本身出任何问题都不能挡住系统处理，否则进程会卡在半死不活的状态。
 */
internal class CrashCapturingHandler(
    private val previous: Thread.UncaughtExceptionHandler?,
    private val onCrash: (Thread, Throwable) -> Unit,
) : Thread.UncaughtExceptionHandler {
    private val handling = AtomicBoolean(false)

    override fun uncaughtException(thread: Thread, throwable: Throwable) {
        if (handling.compareAndSet(false, true)) {
            try {
                onCrash(thread, throwable)
            } catch (_: Throwable) {
                // 采集失败也必须继续走下面的系统崩溃流程
            }
        }
        if (previous != null) {
            previous.uncaughtException(thread, throwable)
        } else {
            Process.killProcess(Process.myPid())
            exitProcess(10)
        }
    }
}
