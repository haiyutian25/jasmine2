//! 请求 credit 聚合（对应 3558 m11630 的 `collectRequestCreditsFromHistory` / `roundCredit`）。

use serde_json::Value;
use std::collections::BTreeMap;

/// 原始 `roundCredit`：`Math.round(100 * e) / 100`。
pub fn round_credit(value: f64) -> f64 {
    (100.0 * value).round() / 100.0
}

/// 原始 `collectRequestCreditsFromHistory`：从历史条目聚合每个 requestId 的 credit。
pub fn collect_request_credits_from_history(history: &[Value]) -> BTreeMap<String, f64> {
    let mut credits: BTreeMap<String, (String, String, f64)> = BTreeMap::new();
    for (index, item) in history.iter().enumerate() {
        let Some(object) = item.as_object() else {
            continue;
        };
        let provider_data = object.get("providerData").and_then(Value::as_object);
        let is_credit_usage = object.get("type").and_then(Value::as_str) == Some("credit-usage");
        let amount = if is_credit_usage {
            provider_data
                .and_then(|data| data.get("credit"))
                .and_then(Value::as_f64)
        } else {
            provider_data
                .and_then(|data| data.get("rawUsage"))
                .and_then(Value::as_object)
                .and_then(|usage| usage.get("credit"))
                .and_then(Value::as_f64)
        };
        let Some(amount) = amount.filter(|value| value.is_finite() && *value > 0.0) else {
            continue;
        };
        let request_id = provider_data
            .and_then(|data| {
                data.get("conversationRequestId")
                    .or_else(|| data.get("requestId"))
            })
            .and_then(Value::as_str);
        let Some(request_id) = request_id.filter(|value| !value.is_empty()) else {
            continue;
        };
        let key_part = if is_credit_usage {
            let stage = provider_data
                .and_then(|data| data.get("stageId"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("#{index}"));
            format!("stage:{stage}")
        } else {
            let message = provider_data
                .and_then(|data| data.get("messageId"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("#{index}"));
            format!("message:{message}")
        };
        let map_key = format!("{request_id}\n{key_part}");
        credits.insert(
            map_key,
            (request_id.to_string(), key_part, amount),
        );
    }
    let mut sums: BTreeMap<String, f64> = BTreeMap::new();
    for (request_id, _, credit) in credits.into_values() {
        *sums.entry(request_id).or_insert(0.0) += credit;
    }
    sums.into_iter()
        .map(|(request_id, credit)| (request_id, round_credit(credit)))
        .collect()
}
