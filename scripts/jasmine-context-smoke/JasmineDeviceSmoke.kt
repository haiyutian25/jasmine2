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
    val promptSeen = AtomicInteger()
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
        ui.mainClock.advanceTimeBy(5500)
        ui.waitForIdle()
        Thread.sleep(650)
        field.assertIsDisplayed().performClick()
        ui.waitUntil(timeoutMillis=4000){ui.onAllNodes(hasSetTextAction() and isFocused()).fetchSemanticsNodes().isNotEmpty()}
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
                val bodyText=ByteArray(len){input.read().toByte()}.toString(Charsets.UTF_8)
                val num=req.incrementAndGet()
                if(bodyText.contains("KeepTheDeadlineInSummary")) promptSeen.set(num)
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
            val profiles=repo.saveModelProfile(ChatModelProfile(id=id,model=id,providerName="本地测试",apiKey="fixture",baseUrl=url,maxInputTokens=12000))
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
                val save=ui.onNodeWithText("保存")
                val limit=ui.onNodeWithText("自动压缩阈值")
                val custom=ui.onNodeWithText("自定义提示词")
                val post=ui.onNodeWithText("回合结束压缩阈值")
                val toggle=ui.onNodeWithText("回合结束后自动压缩")
                val instruction="KeepTheDeadlineInSummary"
                fun checkSaved(settings: ChatCompactionSettings){
                    ui.waitUntil(timeoutMillis=8000){ repo.listModelProfiles().single().compaction==settings }
                    check(repo.loadConfig().baseUrl==url)
                }
                limit.performTextReplacement("91")
                save.assertIsNotEnabled()
                limit.performTextReplacement("70")
                toggle.performScrollTo().performClick()
                post.performScrollTo().performTextReplacement("0")
                save.assertIsNotEnabled()
                post.performTextReplacement("1")
                custom.performScrollTo().performTextReplacement(instruction)
                save.performScrollTo().assertIsEnabled().performClick()
                checkSaved(ChatCompactionSettings(autoCompactThresholdPercent=70,postTurnCompactThresholdPercent=1,compactPrompt=instruction))
                mark("ratio guard, post-turn settings, custom prompt saved")
                ui.mainClock.advanceTimeBy(5500)
                ui.waitForIdle()
                androidx.test.espresso.Espresso.closeSoftKeyboard()
                Thread.sleep(450)
                it.onActivity {a-> a.onBackPressedDispatcher.onBackPressed() }
                until(usage,"back to conversation")
                val longText=first+"。"+"请记录这段用于核对长消息展开和收起的内容。".repeat(32)
                submit(longText)
                until(hasText("自动压缩") and hasAnyAncestor(isDialog()),"post-turn dialog")
                check(req.get()==1)
                val option=ui.onNode(hasText(longText) and isToggleable())
                option.assertIsOff()
                ui.onNodeWithText("查看全文").performScrollTo().performClick()
                option.assertIsOff()
                ui.onNodeWithText("收起").performScrollTo().performClick()
                option.assertIsOff()
                val assistant=ui.onNode(hasText(reply) and isToggleable())
                assistant.performScrollTo().performClick().assertIsOn()
                option.performScrollTo().performClick().assertIsOn()
                ui.waitForIdle()
                capture("post-turn")
                check(req.get()==1)
                hit("固定并压缩")
                waitDone(2)
                check(promptSeen.get()==2)
                mark("post-turn, long text, multi-select and summary instruction OK")
                ui.onNode(usage).performClick()
                until(hasText("上下文管理"),"reopen settings")
                ui.onNodeWithText("上下文管理").performScrollTo().performClick()
                until(hasText("自动压缩阈值"),"check saved settings")
                limit.assertTextContains("70")
                post.assertTextContains("1")
                custom.assertTextContains(instruction)
                ui.onNodeWithText("恢复默认提示词").performScrollTo().performClick()
                ui.onNodeWithText("按 Token 数").performScrollTo().performClick()
                limit.performScrollTo().performTextReplacement("0")
                save.assertIsNotEnabled()
                limit.performTextReplacement("6400")
                toggle.performScrollTo().performClick()
                save.performScrollTo().assertIsEnabled().performClick()
                checkSaved(ChatCompactionSettings(autoCompactTokenLimit=6400))
                mark("fixed limit saved and prompt reset")
                ui.mainClock.advanceTimeBy(5500)
                ui.waitForIdle()
                androidx.test.espresso.Espresso.closeSoftKeyboard()
                Thread.sleep(450)
                it.onActivity {a-> a.onBackPressedDispatcher.onBackPressed() }
                until(usage,"back to chat")
                submit("/compact")
                until(hasText("手动压缩") and hasAnyAncestor(isDialog()),"check two pins")
                assistant.assertIsOn()
                option.assertIsOn()
                check(req.get()==2)
                hit("跳过，继续压缩")
                waitDone(3)
                check(promptSeen.get()==2)
                mark("two pins restored and default instruction used")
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


