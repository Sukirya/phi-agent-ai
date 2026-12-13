use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use phi_domain::contracts::auxiliary::{
    DecisionAnswer, DecisionQuestion, DecisionRequest, DecisionResponse,
};
use phi_domain::contracts::provider::{AuthMode, ProviderProfile};
use phi_domain::contracts::util::truncate_chars;
use phi_i18n as i18n;

use super::DecisionPlugin;

pub(super) struct DecisionEndpoint {
    pub(super) url: String,
    pub(super) profile: ProviderProfile,
    pub(super) model: String,
    api_key: Option<String>,
}

pub(super) enum DecisionCallError {
    Cancelled,
    Failed(String),
}

fn decision_url(base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    if base.ends_with("/decisions") {
        base.to_string()
    } else {
        format!("{base}/decisions")
    }
}

impl DecisionPlugin {
    pub(super) fn endpoint(
        &self,
        config: &super::config::DecisionConfig,
    ) -> Result<DecisionEndpoint, String> {
        if config.model.trim().is_empty() {
            return Err(i18n::t("The decision model is not configured"));
        }
        let resolved = match config
            .provider_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
        {
            Some(id) => self.providers.resolve_for_listing(id)?,
            None => self
                .providers
                .resolve_active_for_listing()?
                .ok_or_else(|| i18n::t("No provider is configured; add one in Settings"))?,
        };
        Ok(DecisionEndpoint {
            url: decision_url(&resolved.profile.base_url),
            model: resolved.profile.resolve_model(&config.model),
            profile: resolved.profile,
            api_key: resolved.api_key,
        })
    }

    pub(super) async fn send_request(
        &self,
        endpoint: &DecisionEndpoint,
        request: &DecisionRequest,
        timeout_ms: u64,
        call_id: String,
        cancel: CancellationToken,
    ) -> Result<DecisionResponse, DecisionCallError> {
        let body = json!({
            "model": endpoint.model,
            "state": request.state,
            "questions": request.questions,
        });
        let mut builder = self.client.post(&endpoint.url).json(&body);
        if let Some(key) = endpoint.api_key.as_deref() {
            builder = match endpoint.profile.auth_mode() {
                AuthMode::Bearer => builder.bearer_auth(key),
                AuthMode::XApiKey => builder.header("x-api-key", key),
                AuthMode::None => builder,
            };
        }
        for (key, value) in &endpoint.profile.headers {
            builder = builder.header(key, value);
        }
        let send = builder.timeout(Duration::from_millis(timeout_ms)).send();
        let response = tokio::select! {
            result = send => result,
            _ = cancel.cancelled() => return Err(DecisionCallError::Cancelled),
        };
        let response = response.map_err(|error| {
            DecisionCallError::Failed(i18n::t_args(
                "Decision request failed: {error}",
                &[("error", error.to_string())],
            ))
        })?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(DecisionCallError::Failed(i18n::t_args(
                "Decision provider returned {status}: {body}",
                &[
                    ("status", status.as_u16().to_string()),
                    ("body", truncate_chars(&text, 1000)),
                ],
            )));
        }
        let value: Value = serde_json::from_str(&text).map_err(|error| {
            DecisionCallError::Failed(i18n::t_args(
                "Decision provider returned invalid JSON: {error}",
                &[("error", error.to_string())],
            ))
        })?;
        Self::parse_response(call_id, request, &value).map_err(DecisionCallError::Failed)
    }

    fn parse_answer(question: &DecisionQuestion, value: &Value) -> Result<DecisionAnswer, String> {
        let clamp_unit = |number: f64| -> Result<f32, String> {
            if !(0.0..=1.0).contains(&number) || number.is_nan() {
                return Err(i18n::t_args(
                    "Decision probability is outside 0..1: {value}",
                    &[("value", number.to_string())],
                ));
            }
            Ok(number as f32)
        };
        match question {
            DecisionQuestion::Noul { .. } => {
                let probability = value
                    .get("probability")
                    .and_then(Value::as_f64)
                    .or_else(|| value.get("noul").and_then(Value::as_f64))
                    .or_else(|| value.as_f64())
                    .ok_or_else(|| {
                        i18n::t("The decision response is missing a noul probability")
                    })?;
                Ok(DecisionAnswer::Noul {
                    probability: clamp_unit(probability)?,
                })
            }
            DecisionQuestion::Choice { criteria, .. } => {
                let choice = value
                    .get("choice")
                    .and_then(Value::as_str)
                    .ok_or_else(|| i18n::t("The decision response is missing a choice"))?
                    .to_string();
                if !criteria.contains_key(&choice) {
                    return Err(i18n::t_args(
                        "The decision model chose an unknown option: {choice}",
                        &[("choice", choice)],
                    ));
                }
                let mut probabilities = BTreeMap::new();
                if let Some(map) = value.get("probabilities").and_then(Value::as_object) {
                    for (key, raw) in map {
                        if let Some(number) = raw.as_f64() {
                            probabilities.insert(key.clone(), clamp_unit(number)?);
                        }
                    }
                }
                let confidence = value
                    .get("confidence")
                    .and_then(Value::as_f64)
                    .map(clamp_unit)
                    .transpose()?
                    .or_else(|| probabilities.get(&choice).copied())
                    .unwrap_or(0.0);
                Ok(DecisionAnswer::Choice {
                    choice,
                    probabilities,
                    confidence,
                })
            }
            DecisionQuestion::Score { .. } => {
                let score = value
                    .get("score")
                    .and_then(Value::as_f64)
                    .ok_or_else(|| i18n::t("The decision response is missing a score"))?;
                let mut distribution = Vec::new();
                if let Some(values) = value.get("distribution").and_then(Value::as_array) {
                    for raw in values {
                        if let Some(number) = raw.as_f64() {
                            distribution.push(number as f32);
                        }
                    }
                }
                let confidence = value
                    .get("confidence")
                    .and_then(Value::as_f64)
                    .map(clamp_unit)
                    .transpose()?
                    .unwrap_or(0.0);
                Ok(DecisionAnswer::Score {
                    score: score as f32,
                    distribution,
                    confidence,
                })
            }
        }
    }

    fn parse_response(
        call_id: String,
        request: &DecisionRequest,
        value: &Value,
    ) -> Result<DecisionResponse, String> {
        let answers_value = value
            .get("answers")
            .and_then(Value::as_object)
            .ok_or_else(|| i18n::t("The decision response has no answers object"))?;
        let mut answers = BTreeMap::new();
        for (id, question) in &request.questions {
            let raw = answers_value.get(id).ok_or_else(|| {
                i18n::t_args(
                    "The decision response is missing answer {id}",
                    &[("id", id.clone())],
                )
            })?;
            answers.insert(id.clone(), Self::parse_answer(question, raw)?);
        }
        let usage = value.get("usage").cloned().unwrap_or(Value::Null);
        let token = |key: &str| -> u64 {
            usage
                .get(key)
                .and_then(Value::as_u64)
                .or_else(|| value.get(key).and_then(Value::as_u64))
                .unwrap_or(0)
        };
        Ok(DecisionResponse {
            call_id,
            answers,
            input_tokens: token("input_tokens").max(token("prompt_tokens")),
            output_tokens: token("output_tokens").max(token("completion_tokens")),
        })
    }
}
