package com.jasmine.feature.home

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.jasmine.domain.model.ChatPinChoice
import com.jasmine.domain.model.ChatRole

/** 选中只修改本地草稿。跳过、返回或点击外部都不提交勾选变化。 */
@Composable
internal fun PinBeforeCompactionDialog(prompt: PinPrompt, onAnswer: (List<Long>?) -> Unit) {
    key(prompt.id) {
        val original = remember { prompt.choices.filter { it.pinned }.map { it.id }.toSet() }
        var selected by rememberSaveable { mutableStateOf(original.toList()) }
        val checked = selected.toSet()
        Dialog(
            onDismissRequest = { onAnswer(null) },
            properties = DialogProperties(usePlatformDefaultWidth = false),
        ) {
            Surface(
                modifier = Modifier.padding(16.dp).widthIn(max = 520.dp).fillMaxWidth(),
                shape = RoundedCornerShape(28.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
            ) {
                Column(Modifier.padding(horizontal = 16.dp, vertical = 12.dp)) {
                    LazyColumn(
                        modifier = Modifier.weight(1f, fill = false),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        item {
                            Column(Modifier.padding(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                Text(
                                    stringResource(if (prompt.manual) R.string.pin_manual else R.string.pin_auto),
                                    color = MaterialTheme.colorScheme.primary,
                                    style = MaterialTheme.typography.labelLarge,
                                )
                                Text(stringResource(R.string.pin_title), style = MaterialTheme.typography.titleLarge)
                                Text(
                                    stringResource(R.string.pin_description),
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                        items(prompt.choices.asReversed(), key = { it.id }) { choice ->
                            PinChoiceRow(choice, choice.id in checked) { enabled ->
                                selected = if (enabled) selected + choice.id else selected - choice.id
                            }
                        }
                    }
                    Button(
                        onClick = { onAnswer(selected) },
                        enabled = checked != original,
                        modifier = Modifier.fillMaxWidth().padding(top = 12.dp),
                    ) {
                        val label = when {
                            selected.isEmpty() && original.isNotEmpty() -> R.string.pin_clear
                            original.isNotEmpty() -> R.string.pin_update
                            else -> R.string.pin_confirm
                        }
                        Text(stringResource(label))
                    }
                    TextButton(onClick = { onAnswer(null) }, modifier = Modifier.fillMaxWidth()) {
                        Text(stringResource(R.string.pin_skip))
                    }
                }
            }
        }
    }
}

@Composable
private fun PinChoiceRow(choice: ChatPinChoice, checked: Boolean, onChange: (Boolean) -> Unit) {
    val colors = MaterialTheme.colorScheme
    var expanded by rememberSaveable { mutableStateOf(false) }
    var truncated by remember { mutableStateOf(false) }
    Surface(
        shape = RoundedCornerShape(16.dp),
        color = if (checked) colors.primaryContainer else colors.surface,
    ) {
        Row(
            Modifier.fillMaxWidth().toggleable(checked, role = Role.Checkbox, onValueChange = onChange)
                .padding(12.dp),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Checkbox(checked, onCheckedChange = null)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                val role = stringResource(if (choice.role == ChatRole.USER) R.string.pin_user else R.string.pin_assistant)
                Text(
                    if (choice.pinned) stringResource(R.string.pin_existing, role) else role,
                    style = MaterialTheme.typography.labelMedium,
                    color = if (checked) colors.onPrimaryContainer else colors.primary,
                )
                Text(
                    choice.text,
                    style = MaterialTheme.typography.bodyMedium,
                    maxLines = if (expanded) Int.MAX_VALUE else 3,
                    overflow = TextOverflow.Ellipsis,
                    onTextLayout = { if (!expanded) truncated = it.hasVisualOverflow },
                )
                if (truncated || expanded) {
                    TextButton(onClick = { expanded = !expanded }) {
                        Text(stringResource(if (expanded) R.string.pin_collapse else R.string.pin_expand))
                    }
                }
            }
        }
    }
}
