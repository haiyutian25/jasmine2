package com.jasmine.feature.home

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ModalBottomSheetProperties
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle

@Composable
internal fun LinuxSettingsRoute(viewModel: LinuxViewModel = hiltViewModel()) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    DisposableEffect(viewModel) {
        onDispose { viewModel.stop() }
    }
    LinuxSettingsPage(state, viewModel::install, viewModel::enable, viewModel::run, viewModel::stop, viewModel::refresh)
}

@Composable
internal fun LinuxSettingsPage(
    state: LinuxState,
    onInstall: () -> Unit,
    onEnable: (Boolean) -> Unit,
    onRun: (String) -> Unit,
    onStop: () -> Unit,
    onRefresh: () -> Unit,
) {
    val status = state.status
    val colors = MaterialTheme.colorScheme
    val text = MaterialTheme.typography
    SettingsMenuLayout(stringResource(R.string.linux_title)) {
        Column(
            Modifier.fillMaxSize().imePadding().verticalScroll(rememberScrollState()).padding(SettingsListPadding),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            SettingsGroup {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("Alpine Linux 3.25.1", style = text.titleLarge)
                    if (status != null) {
                        val label = stringResource(if (status.installed) R.string.linux_ready else R.string.linux_pending)
                        Text("PRoot · ${status.architecture} · $label", style = text.labelLarge, color = colors.primary)
                    }
                    Text(stringResource(R.string.linux_intro), style = text.bodyMedium, color = colors.onSurfaceVariant)
                    if (status?.installed == false) {
                        Button(onClick = onInstall, enabled = !state.busy, modifier = Modifier.fillMaxWidth()) {
                            Text(stringResource(if (state.busy) R.string.linux_working else R.string.linux_setup))
                        }
                    }
                }
                if (status?.installed == true) {
                    SettingsGroupDivider(inset = false)
                    Row(
                        Modifier.fillMaxWidth().toggleable(
                            value = status.enabled,
                            enabled = !state.busy,
                            role = Role.Switch,
                            onValueChange = onEnable,
                        )
                            .padding(16.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text(stringResource(R.string.linux_chat), style = text.titleSmall)
                            Text(stringResource(R.string.linux_scope), style = text.bodySmall, color = colors.onSurfaceVariant)
                        }
                        Switch(checked = status.enabled, onCheckedChange = null, enabled = !state.busy)
                    }
                }
            }
            Text(stringResource(R.string.linux_risk), Modifier.padding(horizontal = 6.dp), style = text.bodyMedium)
            if (status?.installed == true) {
                var command by remember { mutableStateOf("cat /etc/alpine-release && uname -m") }
                val tooLong = command.toByteArray().size > 4096
                OutlinedTextField(
                    value = command,
                    onValueChange = { command = it },
                    modifier = Modifier.fillMaxWidth(),
                    enabled = !state.busy,
                    isError = tooLong,
                    textStyle = text.bodyMedium.copy(fontFamily = FontFamily.Monospace),
                    label = { Text(stringResource(R.string.linux_manual)) },
                    minLines = 2,
                    maxLines = 6,
                )
                Text(
                    stringResource(if (tooLong) R.string.linux_too_long else R.string.linux_hint),
                    style = text.bodySmall,
                    color = if (tooLong) colors.error else colors.onSurfaceVariant,
                )
                if (state.running) {
                    TextButton(onClick = onStop, modifier = Modifier.fillMaxWidth()) {
                        Text(stringResource(R.string.linux_stop))
                    }
                } else {
                    Button(
                        onClick = { onRun(command) },
                        enabled = !state.busy && command.isNotBlank() && !tooLong,
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text(stringResource(R.string.linux_run)) }
                }
            }
            if (state.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            if (state.failed) {
                Text(stringResource(R.string.linux_failed), color = colors.error)
                if (status == null) TextButton(onClick = onRefresh) { Text(stringResource(R.string.linux_retry)) }
            }
            state.result?.let { result ->
                Text(
                    stringResource(R.string.linux_exit, result.exitCode),
                    style = text.labelLarge,
                    color = if (result.exitCode == 0) colors.primary else colors.error,
                )
                if (result.output.isNotEmpty()) {
                    LinuxText(result.output, Modifier.heightIn(max = 300.dp).verticalScroll(rememberScrollState()))
                }
            }
        }
    }
}

@Composable
private fun LinuxText(content: String, modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    Surface(shape = RoundedCornerShape(14.dp), color = colors.inverseSurface, contentColor = colors.inverseOnSurface) {
        SelectionContainer {
            Text(
                content,
                modifier = modifier.fillMaxWidth().padding(14.dp),
                style = MaterialTheme.typography.bodyMedium.copy(
                    fontFamily = FontFamily.Monospace,
                    textDirection = TextDirection.Ltr,
                ),
            )
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun LinuxCommandSheet(prompt: LinuxPrompt, onAnswer: (Boolean) -> Unit) {
    key(prompt.id) {
        ModalBottomSheet(
            // 只有明确点击按钮才能答复当前命令，滑动仅用于查看内容。
            onDismissRequest = {},
            sheetState = rememberBottomSheetState(
                initialValue = SheetValue.Hidden,
                enabledValues = setOf(SheetValue.Hidden, SheetValue.Expanded),
            ),
            sheetGesturesEnabled = false,
            dragHandle = null,
            properties = ModalBottomSheetProperties(
                shouldDismissOnBackPress = false,
                shouldDismissOnClickOutside = false,
            ),
        ) {
            Column(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 24.dp).padding(top = 24.dp, bottom = 16.dp),
                verticalArrangement = Arrangement.spacedBy(20.dp),
            ) {
                Text(stringResource(R.string.linux_review), style = MaterialTheme.typography.titleLarge)
                Column(
                    modifier = Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(
                            stringResource(R.string.linux_purpose),
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.primary,
                        )
                        Text(prompt.purpose, style = MaterialTheme.typography.bodyLarge)
                    }
                    LinuxText(prompt.command)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    val buttonModifier = Modifier.weight(1f).heightIn(min = 48.dp)
                    OutlinedButton(onClick = { onAnswer(false) }, modifier = buttonModifier) {
                        Text(stringResource(R.string.linux_deny))
                    }
                    Button(onClick = { onAnswer(true) }, modifier = buttonModifier) {
                        Text(stringResource(R.string.linux_allow))
                    }
                }
            }
        }
    }
}
