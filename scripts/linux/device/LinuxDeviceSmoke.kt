package com.lhzkml.ja

import android.graphics.Bitmap
import android.os.Bundle
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.jasmine.domain.model.ChatModelProfile
import com.jasmine.domain.repository.AgentChatRepository
import com.jasmine.domain.repository.LinuxRepository
import dagger.hilt.android.testing.HiltAndroidRule
import dagger.hilt.android.testing.HiltAndroidTest
import java.io.File
import java.net.InetAddress
import java.net.ServerSocket
import java.util.concurrent.CopyOnWriteArrayList
import javax.inject.Inject
import kotlin.concurrent.thread
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@HiltAndroidTest
@RunWith(AndroidJUnit4::class)
class LinuxDeviceSmoke {
    @get:Rule(order = 0) val hilt = HiltAndroidRule(this)
    @get:Rule(order = 1) val ui = createEmptyComposeRule()
    @Inject lateinit var linux: LinuxRepository
    @Inject lateinit var chat: AgentChatRepository
    private val ins get() = InstrumentationRegistry.getInstrumentation()
    private val requests = CopyOnWriteArrayList<JSONObject>()
    private val send = hasContentDescription("发送") and hasClickAction()
    private val denied = "touch denied"
    private val allowed = "test ! -e denied && cat proof && pwd"
    private val deniedPurpose = "创建一个用于测试拒绝操作的文件。"
    private val allowedPurpose = "确认未创建文件，再读取验证内容并检查工作目录。"

    private fun mark(step: String) = ins.sendStatus(2, Bundle().apply { putString("stream", "\nCHECK $step\n") })

    private fun until(matcher: SemanticsMatcher) {
        ui.waitUntil(timeoutMillis = 30000) { ui.onAllNodes(matcher).fetchSemanticsNodes().isNotEmpty() }
    }

    private fun click(label: String) {
        val matcher = hasText(label) and hasClickAction() and isEnabled()
        until(matcher)
        ui.onNode(matcher).performClick()
    }

    private fun capture(name: String, dialog: Boolean = false) {
        val node = if (dialog) ui.onNode(isDialog()) else ui.onRoot()
        File(ins.targetContext.cacheDir, "$name.png").outputStream().use {
            node.captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it)
        }
    }

    private fun submit(text: String) {
        until(send)
        ui.onNode(hasSetTextAction()).performClick().performTextReplacement(text)
        ui.onNode(send).assertIsEnabled().performClick()
    }

    @Test fun linuxChat() {
        check(ins.targetContext.packageName == "com.lhzkml.ja.linuxcheck")
        hilt.inject()
        ServerSocket(0, 5, InetAddress.getByName("127.0.0.1")).use { server ->
            thread(isDaemon = true) { serve(server) }
            val profile = ChatModelProfile(
                id = "linux-test", model = "demo", providerName = "本机测试", apiKey = "fixture",
                baseUrl = "http://127.0.0.1:" + server.localPort + "/v1", maxInputTokens = 100000,
            )
            chat.saveModelProfile(profile)
            runBlocking { linux.enableForChat(false) }
            ActivityScenario.launch(MainActivity::class.java).use { scenario ->
                until(hasSetTextAction())
                ui.mainClock.advanceTimeBy(5500)
                ui.waitForIdle()
                mark("open Linux settings")
                ui.onAllNodes(hasContentDescription("设置") and hasClickAction()).onFirst().performClick()
                until(hasText("Linux 环境"))
                ui.onNodeWithText("Linux 环境").performScrollTo().performClick()
                if (!runBlocking { linux.status().installed }) {
                    click("安装并检查")
                    until(hasText("退出码", substring = true) or hasText("未能完成操作", substring = true))
                    capture("linux-install")
                    ui.onNodeWithText("退出码 0").assertExists()
                }
                mark("installed and verified")
                val toggle = hasText("允许 AI 请求执行命令") and isToggleable()
                ui.onNode(toggle).assertIsOff()
                ui.onNodeWithText("本机命令").performScrollTo()
                    .performTextReplacement("printf 'jasmine-%d\n' 63 > proof && cat proof && cat /etc/alpine-release && apk --version")
                click("运行命令")
                until(hasText("jasmine-63", substring = true))
                ui.onNodeWithText("退出码 0").assertExists()
                ui.onNodeWithText("jasmine-63", substring = true).performScrollTo()
                capture("linux-command")
                check(requests.isEmpty())
                mark("manual command persisted locally")
                ui.onNode(toggle).performScrollTo().performClick()
                until(toggle and isOn())
                scenario.onActivity { it.onBackPressedDispatcher.onBackPressed() }
                until(hasText("模型服务"))
                scenario.onActivity { it.onBackPressedDispatcher.onBackPressed() }
                submit("检查命令确认")
                until(hasText(denied) and hasAnyAncestor(isDialog()))
                ui.onNode(hasText(deniedPurpose) and hasAnyAncestor(isDialog())).assertIsDisplayed()
                check(requests.single().getJSONArray("tools").toString().contains("linux_shell"))
                capture("linux-confirm", dialog = true)
                click("拒绝")
                until(hasText(allowed) and hasAnyAncestor(isDialog()))
                ui.onNode(hasText(allowedPurpose) and hasAnyAncestor(isDialog())).assertIsDisplayed()
                check(requests[1].getJSONArray("messages").toString().contains("E_TOOL_CONFIRMATION_REQUIRED"))
                mark("denial returned to model")
                click("仅允许这次")
                until(hasText("本地验证通过", substring = true))
                ui.onNodeWithText(deniedPurpose).assertExists()
                ui.onNodeWithText(allowedPurpose).assertIsDisplayed()
                ui.onNodeWithText("jasmine-63", substring = true).assertDoesNotExist()
                ui.onNodeWithText(allowedPurpose).performClick()
                until(hasText("jasmine-63", substring = true))
                val result = requests[2].getJSONArray("messages").toString()
                check(result.contains("exit_code=0") && result.contains("jasmine-63") && result.contains("root"))
                check(runBlocking { linux.run("test ! -e denied").exitCode } == 0)
                mark("approval and output returned")
                until(send)
                runBlocking { linux.enableForChat(false) }
                submit("再次检查")
                until(hasText("已关闭", substring = true))
                check(requests[3].optJSONArray("tools")?.toString()?.contains("linux_shell") != true)
                mark("disabled on next turn")
            }
        }
    }

    private fun serve(server: ServerSocket) {
        while (!server.isClosed) {
            val socket = try { server.accept() } catch (_: java.net.SocketException) { break }
            socket.use {
                it.soTimeout = 10000
                val input = it.getInputStream().buffered()
                var length = 0
                while (true) {
                    val line = StringBuilder()
                    while (true) {
                        val b = input.read()
                        if (b < 0) return@use
                        if (b == 10) break
                        if (b != 13) line.append(b.toChar())
                    }
                    if (line.isEmpty()) break
                    if (line.startsWith("Content-Length:", true)) length = line.toString().substringAfter(':').trim().toInt()
                }
                val bytes = ByteArray(length)
                java.io.DataInputStream(input).readFully(bytes)
                requests.add(JSONObject(bytes.toString(Charsets.UTF_8)))
                val n = requests.size
                val command = if (n == 1) denied else allowed
                val purpose = if (n == 1) deniedPurpose else allowedPurpose
                val arguments = JSONObject.quote(JSONObject().put("command", command).put("purpose", purpose).toString())
                val answer = if (n <= 2) {
                    """{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"test$n","type":"function","function":{"name":"linux_shell","arguments":$arguments}}]},"finish_reason":"tool_calls"}]}"""
                } else {
                    val reply = if (n == 3) "本地验证通过" else "已关闭"
                    """{"choices":[{"delta":{"content":"$reply"},"finish_reason":"stop"}]}"""
                }
                val body = "data: $answer\n\ndata: [DONE]\n\n".toByteArray()
                val headers = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\nContent-Length: " + body.size + "\r\n\r\n"
                it.getOutputStream().apply { write(headers.toByteArray()); write(body); flush() }
            }
        }
    }
}
