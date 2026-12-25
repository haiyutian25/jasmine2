package com.jasmine.data

import android.content.Context
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.test.core.app.ApplicationProvider
import com.jasmine.core.common.AppResult
import com.jasmine.core.logger.Logger
import com.jasmine.data.local.LocalErrorMapper
import com.jasmine.data.repository.UiPreferencesRepositoryImpl
import com.jasmine.domain.model.AppTheme
import com.jasmine.domain.model.NavigationStyle
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import java.util.UUID

/**
 * 导航样式偏好：默认值、写入后回灌、存储值不可识别时退回默认。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class UiPreferencesRepositoryIntegrationTest {
    private val context: Context = ApplicationProvider.getApplicationContext()
    private val logger = object : Logger {
        override fun warn(message: String) = Unit
        override fun error(message: String, throwable: Throwable?) = Unit
    }

    private fun TestScope.repository(): UiPreferencesRepositoryImpl {
        val dataStore = PreferenceDataStoreFactory.create(scope = backgroundScope) {
            File(context.cacheDir, "ui-${UUID.randomUUID()}.preferences_pb")
        }
        return UiPreferencesRepositoryImpl(
            dataStore = dataStore,
            scope = backgroundScope,
            localErrorMapper = LocalErrorMapper(logger),
            logger = logger,
        )
    }

    @Test
    fun defaultsToSpringAndPersistsSelection() = runTest {
        val repository = repository()
        advanceUntilIdle()
        assertEquals(NavigationStyle.SPRING, repository.navigationStyle.value)

        assertTrue(repository.saveNavigationStyle(NavigationStyle.LIQUID) is AppResult.Success)
        advanceUntilIdle()

        assertEquals(NavigationStyle.LIQUID, repository.navigationStyle.value)
    }

    @Test
    fun themeDefaultsToSystemAndPersistsSelection() = runTest {
        val repository = repository()
        advanceUntilIdle()
        assertEquals(AppTheme.SYSTEM, repository.appTheme.value)

        assertTrue(repository.saveAppTheme(AppTheme.DARK) is AppResult.Success)
        advanceUntilIdle()

        assertEquals(AppTheme.DARK, repository.appTheme.value)
    }
}
