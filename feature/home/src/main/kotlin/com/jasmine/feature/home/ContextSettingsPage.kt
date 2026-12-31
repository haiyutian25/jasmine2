package com.jasmine.feature.home

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.jasmine.domain.model.ChatCompactionSettings
import com.jasmine.domain.model.ChatModelProfile

/** 与运行时相同，固定 Token 阈值只能提前触发，不能越过 90% 上限。 */
internal fun ChatCompactionSettings.triggerTokens(window: Long?): Long? {
    val size = window?.takeIf { it > 0 } ?: return autoCompactTokenLimit
    fun percent(value: Int) = size / 100 * value + size % 100 * value / 100
    val cap = percent(90)
    val configured = autoCompactTokenLimit ?: autoCompactThresholdPercent?.let { percent(it).coerceAtLeast(1) }
    return minOf(cap, configured ?: cap)
}

@Composable
internal fun ChatCompactionSettings.triggerLabel(window: Long?): String {
    val tokens = triggerTokens(window) ?: return stringResource(R.string.context_unknown_window)
    val quantity = tokens.coerceAtMost(Int.MAX_VALUE.toLong()).toInt()
    return if (autoCompactTokenLimit == null) {
        pluralStringResource(R.plurals.context_trigger_percent, quantity, autoCompactThresholdPercent ?: 90, tokens)
    } else {
        pluralStringResource(R.plurals.context_trigger_tokens, quantity, tokens)
    }
}

@Composable
internal fun ContextSettingsPage(
    profile: ChatModelProfile?,
    onSave: (String, ChatCompactionSettings) -> Unit,
    onOpenModels: () -> Unit,
) {
    SettingsMenuLayout(stringResource(R.string.context_settings)) {
        Column(
            Modifier.fillMaxSize().imePadding().verticalScroll(rememberScrollState()).padding(SettingsListPadding),
        ) {
            if (profile == null) {
                SettingsGroup {
                    Column(Modifier.padding(16.dp)) {
                        Text(stringResource(R.string.settings_model_setup_hint))
                        TextButton(onClick = onOpenModels) { Text(stringResource(R.string.settings_model_provider)) }
                    }
                }
            } else {
                key(profile.id) {
                    Text(
                        stringResource(R.string.settings_model_current, profile.model),
                        modifier = Modifier.padding(horizontal = 6.dp),
                        style = MaterialTheme.typography.titleMedium,
                    )
                    Hint(stringResource(R.string.context_scope), Modifier.padding(horizontal = 6.dp, vertical = 4.dp))
                    ContextForm(profile) { onSave(profile.id, it) }
                }
            }
        }
    }
}

@Composable
private fun ContextForm(profile: ChatModelProfile, onSave: (ChatCompactionSettings) -> Unit) {
    val saved = profile.compaction ?: ChatCompactionSettings()
    var fixed by rememberSaveable { mutableStateOf(saved.autoCompactTokenLimit != null) }
    var percent by rememberSaveable { mutableStateOf((saved.autoCompactThresholdPercent ?: 90).toString()) }
    var tokens by rememberSaveable { mutableStateOf(saved.autoCompactTokenLimit?.toString().orEmpty()) }
    var postTurn by rememberSaveable { mutableStateOf(saved.postTurnCompactThresholdPercent > 0) }
    var postPercent by rememberSaveable {
        mutableStateOf((saved.postTurnCompactThresholdPercent.takeIf { it > 0 } ?: 90).toString())
    }
    var prompt by rememberSaveable { mutableStateOf(saved.compactPrompt.orEmpty()) }
    val autoValid = if (fixed) (tokens.toLongOrNull() ?: 0) > 0 else percent.toIntOrNull() in 1..90
    val postValid = !postTurn || postPercent.toIntOrNull() in 1..100
    val draft = ChatCompactionSettings(
        autoCompactTokenLimit = if (fixed) tokens.toLongOrNull() else null,
        autoCompactThresholdPercent = if (fixed) null else percent.toIntOrNull()?.takeUnless { it == 90 },
        postTurnCompactThresholdPercent = if (postTurn) postPercent.toIntOrNull() ?: 0 else 0,
        compactPrompt = prompt.takeIf { it.isNotBlank() },
    )
    val window = profile.effectiveContextSize
    SettingsSectionLabel(stringResource(R.string.context_auto))
    SettingsGroup {
        Column(Modifier.padding(horizontal = 16.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilterChip(!fixed, onClick = { fixed = false }, label = { Text(stringResource(R.string.context_ratio)) })
                FilterChip(fixed, onClick = { fixed = true }, label = { Text(stringResource(R.string.context_count)) })
            }
            LimitField(
                label = stringResource(R.string.context_auto_limit),
                value = if (fixed) tokens else percent,
                onValue = { if (fixed) tokens = it else percent = it },
                suffix = if (fixed) "Token" else "%",
                error = when {
                    autoValid -> null
                    fixed -> stringResource(R.string.context_tokens_error)
                    else -> stringResource(R.string.context_ratio_error)
                },
            )
            if (autoValid) Hint(draft.triggerLabel(window))
            if (fixed && window != null) Hint(stringResource(R.string.context_cap))
        }
        SettingsGroupDivider(inset = false)
        Row(
            Modifier.fillMaxWidth().toggleable(postTurn, role = Role.Switch) { postTurn = it }.padding(16.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(stringResource(R.string.context_post_turn), style = MaterialTheme.typography.titleSmall)
                Hint(stringResource(R.string.context_post_hint))
            }
            Switch(checked = postTurn, onCheckedChange = null)
        }
        if (postTurn) {
            Column(Modifier.padding(start = 16.dp, end = 16.dp, bottom = 16.dp)) {
                LimitField(
                    label = stringResource(R.string.context_post_limit),
                    value = postPercent,
                    onValue = { postPercent = it },
                    suffix = "%",
                    error = if (postValid) null else stringResource(R.string.context_post_error),
                )
                val hint = if (window == null) R.string.context_post_no_window else R.string.context_post_budget
                Hint(stringResource(hint), Modifier.padding(top = 8.dp))
            }
        }
    }
    SettingsSectionLabel(stringResource(R.string.context_prompt))
    SettingsGroup {
        Column(Modifier.padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 4.dp)) {
            Hint(stringResource(R.string.context_prompt_hint))
            OutlinedTextField(
                value = prompt,
                onValueChange = { prompt = it },
                label = { Text(stringResource(R.string.context_prompt_custom)) },
                placeholder = { Text(stringResource(R.string.context_prompt_default)) },
                modifier = Modifier.fillMaxWidth().padding(top = 10.dp),
                minLines = 3,
                maxLines = 8,
            )
            TextButton(
                onClick = { prompt = "" },
                enabled = prompt.isNotEmpty(),
                modifier = Modifier.align(Alignment.End),
            ) { Text(stringResource(R.string.context_reset_prompt)) }
        }
    }
    Button(
        onClick = { onSave(draft) },
        enabled = autoValid && postValid && draft != saved,
        modifier = Modifier.fillMaxWidth().padding(top = 18.dp),
    ) { Text(stringResource(R.string.settings_model_save)) }
}

@Composable
private fun LimitField(label: String, value: String, onValue: (String) -> Unit, suffix: String, error: String?) {
    OutlinedTextField(
        value = value,
        onValueChange = { if (it.all { c -> c in '0'..'9' }) onValue(it) },
        label = { Text(label) },
        suffix = { Text(suffix) },
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
        singleLine = true,
        isError = error != null,
        modifier = Modifier.fillMaxWidth(),
    )
    if (error != null) Text(error, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
}

@Composable
private fun Hint(text: String, modifier: Modifier = Modifier) {
    Text(text, modifier, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
}
