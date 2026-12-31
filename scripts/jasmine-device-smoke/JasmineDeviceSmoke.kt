package com.lhzkml.ja

import android.content.Context
import android.graphics.Bitmap
import android.os.Bundle
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.jasmine.domain.model.ChatCompactionSettings
import com.jasmine.domain.model.ChatModelProfile
import com.jasmine.domain.repository.AgentChatRepository
import dagger.hilt.android.testing.HiltAndroidRule
import dagger.hilt.android.testing.HiltAndroidTest
import java.io.File
import java.net.InetAddress
import java.net.ServerSocket
import java.util.concurrent.atomic.AtomicInteger
import javax.inject.Inject
import kotlin.concurrent.thread
import org.junit.*
import org.junit.runner.RunWith

@HiltAndroidTest
@RunWith(AndroidJUnit4::class)
class JasmineDeviceSmoke {
    @get:Rule(order = 0) val hilt = HiltAndroidRule(this)
    @get:Rule(order = 1) val ui = createEmptyComposeRule()
    @Inject lateinit var repo: AgentChatRepository
    val ins get() = InstrumentationRegistry.getInstrumentation()
    val ctx get() = ins.targetContext
    val req = AtomicInteger()
    val first = "请保留周五交付的约定"
    val reply = "已记下，周五交付。"
    val send = hasContentDescription("发送") and hasClickAction()
    fun mark(label: String) {
        ins.sendStatus(2,Bundle().apply {putString("stream","\nCHECK $label requests="+req.get()+"\n")})
    }
    fun until(matcher: SemanticsMatcher, label: String) {
        mark(label)
        ui.waitUntil(timeoutMillis = 18000) { ui.onAllNodes(matcher).fetchSemanticsNodes().isNotEmpty() }
    }
    fun hit(text: String) = ui.onNode(hasText(text) and hasClickAction()).assertIsEnabled().performClick()
    fun submit(msg: String) {
        until(send,"composer")
        val field=ui.onNode(hasSetTextAction())
        field.performClick()
        field.assertIsFocused()
        field.performTextReplacement(msg)
        ui.onNode(send).assertIsEnabled().performClick()
    }
    fun waitDone(n: Int) {
        ui.waitUntil(timeoutMillis = 20000) { req.get()>=n && ui.onAllNodes(send).fetchSemanticsNodes().isNotEmpty() }
        ui.waitForIdle()
        check(req.get()==n)
    }
    fun capture(label: String) {
        val bitmap=ui.onNode(isDialog()).captureToImage().asAndroidBitmap()
        File(ctx.cacheDir,"jasmine-ctest-$label.png").outputStream().use {
            bitmap.compress(Bitmap.CompressFormat.PNG,100,it)
        }
    }
    fun clearFixture(){
        val folder = File(ctx.cacheDir,"jasmine-pin-device-ctest")
        check(folder.canonicalFile.parentFile==ctx.cacheDir.canonicalFile)
        if(folder.exists()) check(folder.deleteRecursively())
        ctx.deleteSharedPreferences("jasmine-pin-device-ctest")
    }
    fun serve(server:ServerSocket) = thread(isDaemon=true) {
        while(!server.isClosed) {
            val socket=try{server.accept()}catch(e:Exception){break}
            socket.use { s->
                s.soTimeout=8000
                val input=s.getInputStream().buffered()
                var len=0
                while(true) {
                    val line=StringBuilder()
                    while(true) {
                        val b=input.read()
                        if(b<0) return@use
                        if(b==10) break
                        if(b!=13) line.append(b.toChar())
                    }
                    if(line.isEmpty()) break
                    if(line.startsWith("Content-Length:", true)) len=line.toString().substringAfter(':').trim().toInt()
                }
                repeat(len){input.read()}
                val num=req.incrementAndGet()
                val answer=when(num){1->reply;4->"第二次回复";else->"交付时间已确认。"}
                val body=("data: {\"choices\":[{\"delta\":{\"content\":\""+answer+"\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n").toByteArray()
                val header="HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\nContent-Length: "+body.size+"\r\n\r\n"
                s.getOutputStream().apply {write(header.toByteArray());write(body);flush()}
            }
        }
    }
    @Test fun realChat() {
        clearFixture()
        hilt.inject()
        val server=ServerSocket(0,5,InetAddress.getByName("127.0.0.1"))
        val worker=serve(server)
        try{
            val url="http://127.0.0.1:"+server.localPort+"/v1"
            val id="jasmine-device-test"
            check(repo.listConversations().isEmpty() && repo.listModelProfiles().isEmpty())
            val profiles=repo.saveModelProfile(ChatModelProfile(id=id,model=id,providerName="本地测试",apiKey="fixture",baseUrl=url,maxInputTokens=100000))
            check(profiles.single().id==id && repo.loadConfig().baseUrl==url)
            mark("fixture ready")
            ActivityScenario.launch(MainActivity::class.java).use {
                until(hasSetTextAction(),"chat started")
                ui.mainClock.advanceTimeBy(5500)
                ui.waitForIdle()
                val usage=hasText("%",substring=true) and hasClickAction()
                until(usage, "open empty context")
                ui.onNode(usage).performClick()
                until(hasText("立即压缩"), "context sheet")
                ui.onNodeWithText("立即压缩").performScrollTo().assertIsNotEnabled()
                ui.onNodeWithText("上下文管理").performScrollTo().performClick()
                until(hasText("自动压缩阈值"), "context management")
                ui.onNodeWithText("自动压缩阈值").assertIsDisplayed()
                it.onActivity {a-> a.onBackPressedDispatcher.onBackPressed() }
                until(hasSetTextAction(),"back to chat")
                submit(first)
                waitDone(1)
                mark("first turn OK")
                ui.onNode(usage).performClick()
                until(hasText("立即压缩"),"manual button")
                ui.onNodeWithText("立即压缩").performScrollTo().assertIsEnabled().performClick()
                until(hasText("手动压缩") and hasAnyAncestor(isDialog()),"manual dialog")
                val choice=hasText(reply) and isToggleable()
                val row=ui.onNode(choice)
                row.assertIsOff().performClick().assertIsOn()
                ui.onNode(hasText(first) and isToggleable()).assertIsOff()
                capture("manual")
                check(req.get()==1)
                hit("固定并压缩")
                waitDone(2)
                mark("manual pin OK")
                check(repo.saveCompactionSettings(id,ChatCompactionSettings(autoCompactTokenLimit=1)))
                submit("接下来检查自动压缩")
                until(hasText("自动压缩") and hasAnyAncestor(isDialog()),"automatic dialog")
                row.assertIsOn()
                ui.onNode(hasText(first) and isToggleable()).performClick().assertIsOn()
                capture("automatic")
                check(req.get()==2)
                hit("跳过，继续压缩")
                waitDone(4)
                mark("automatic skip OK")
                submit("/compact")
                until(hasText("手动压缩") and hasAnyAncestor(isDialog()),"verify skipped change")
                row.performScrollTo().assertIsOn().performClick().assertIsOff()
                ui.onNode(hasText(first) and isToggleable()).performScrollTo().assertIsOff()
                check(req.get()==4)
                hit("取消固定并压缩")
                waitDone(5)
                mark("unpin OK")
                submit("/compact")
                until(hasText("手动压缩") and hasAnyAncestor(isDialog()),"verify unpin")
                ui.onAllNodes(isToggleable() and isOn()).assertCountEquals(0)
                ui.onNodeWithText("固定并压缩").assertIsNotEnabled()
                hit("跳过，继续压缩")
                waitDone(6)
                check(repo.listConversations().size==1)
                mark("all checks passed")
            }
        } finally {
            server.close()
            worker.join(1000)
            repo.cancel()
            clearFixture()
        }
    }
}
