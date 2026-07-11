use anyhow::{Context, Result, anyhow};
use async_openai::config::OpenAIConfig;
use async_openai::{Client, types::responses::ResponseStream};
use async_trait::async_trait;
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::sync::mpsc;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StreamUpdate {
    TextDelta(String),
}

#[derive(Clone, Debug, Default)]
pub struct ResponseTurn {
    pub response_id: Option<String>,
    pub text: String,
    pub output: Vec<Value>,
}

#[async_trait]
pub trait OpenAiTransport: Send + Sync {
    async fn stream_response(
        &self,
        request: Value,
        updates: mpsc::UnboundedSender<StreamUpdate>,
    ) -> Result<ResponseTurn>;

    async fn embeddings(
        &self,
        model: &str,
        dimensions: usize,
        inputs: &[String],
    ) -> Result<Vec<Vec<f32>>>;

    async fn web_search(
        &self,
        model: &str,
        context_size: &str,
        max_output_tokens: u32,
        query: &str,
    ) -> Result<String> {
        let _ = (model, context_size, max_output_tokens, query);
        Err(anyhow!("web search is unavailable on this transport"))
    }
}

#[derive(Clone)]
pub struct SdkOpenAi {
    client: Client<OpenAIConfig>,
}

impl SdkOpenAi {
    pub fn new(api_key: impl Into<String>, timeout: Duration) -> Result<Self> {
        let config = OpenAIConfig::new().with_api_key(api_key);
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .context("build OpenAI HTTP client")?;
        Ok(Self {
            client: Client::with_config(config).with_http_client(http),
        })
    }
}

#[async_trait]
impl OpenAiTransport for SdkOpenAi {
    async fn stream_response(
        &self,
        mut request: Value,
        updates: mpsc::UnboundedSender<StreamUpdate>,
    ) -> Result<ResponseTurn> {
        request["stream"] = Value::Bool(true);
        let first_attempt = self
            .client
            .responses()
            .create_stream_byot(request.clone())
            .await;
        let mut stream: ResponseStream = match first_attempt {
            Ok(stream) => stream,
            Err(error)
                if request.get("include").is_some()
                    && encrypted_reasoning_is_unsupported(&error.to_string()) =>
            {
                request
                    .as_object_mut()
                    .expect("Responses request is an object")
                    .remove("include");
                self.client
                    .responses()
                    .create_stream_byot(request)
                    .await
                    .context(
                        "start OpenAI Responses stream after removing unsupported encrypted reasoning",
                    )?
            }
            Err(error) => return Err(error).context("start OpenAI Responses stream"),
        };

        let mut turn = ResponseTurn::default();
        let mut completed = false;
        while let Some(event) = stream.next().await {
            let event = serde_json::to_value(event.context("read OpenAI Responses stream")?)?;
            match event
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default()
            {
                "response.output_text.delta" => {
                    if let Some(delta) = event.get("delta").and_then(Value::as_str) {
                        turn.text.push_str(delta);
                        let _ = updates.send(StreamUpdate::TextDelta(delta.to_string()));
                    }
                }
                "response.output_item.done" => {
                    if let Some(item) = event.get("item") {
                        turn.output.push(item.clone());
                    }
                }
                "response.completed" => {
                    completed = true;
                    if let Some(response) = event.get("response") {
                        turn.response_id = response
                            .get("id")
                            .and_then(Value::as_str)
                            .map(str::to_string);
                        if let Some(output) = response.get("output").and_then(Value::as_array) {
                            turn.output = output.clone();
                        }
                        if turn.text.is_empty() {
                            turn.text = response
                                .get("output_text")
                                .and_then(Value::as_str)
                                .map(str::to_string)
                                .unwrap_or_else(|| output_text(&turn.output));
                        }
                    }
                }
                "response.failed" | "response.incomplete" => {
                    let message = event
                        .pointer("/response/error/message")
                        .or_else(|| event.pointer("/response/incomplete_details/reason"))
                        .and_then(Value::as_str)
                        .unwrap_or("OpenAI response did not complete");
                    return Err(anyhow!(message.to_string()));
                }
                "error" => {
                    let message = event
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("OpenAI stream error");
                    return Err(anyhow!(message.to_string()));
                }
                _ => {}
            }
        }
        if !completed {
            return Err(anyhow!("OpenAI stream ended without response.completed"));
        }
        if turn.text.is_empty() {
            turn.text = output_text(&turn.output);
        }
        Ok(turn)
    }

    async fn embeddings(
        &self,
        model: &str,
        dimensions: usize,
        inputs: &[String],
    ) -> Result<Vec<Vec<f32>>> {
        if inputs.is_empty() {
            return Ok(Vec::new());
        }
        let request = json!({
            "model": model,
            "input": inputs,
            "dimensions": dimensions,
            "encoding_format": "float"
        });
        let response: Value = self
            .client
            .embeddings()
            .create_byot(request)
            .await
            .context("create OpenAI embeddings")?;
        let mut data = response
            .get("data")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        data.sort_by_key(|item| {
            item.get("index")
                .and_then(Value::as_u64)
                .unwrap_or(u64::MAX)
        });
        let vectors = data
            .into_iter()
            .map(|item| {
                item.get("embedding")
                    .and_then(Value::as_array)
                    .ok_or_else(|| anyhow!("embedding response is missing vector"))?
                    .iter()
                    .map(|number| {
                        number
                            .as_f64()
                            .map(|value| value as f32)
                            .ok_or_else(|| anyhow!("embedding contains a non-number"))
                    })
                    .collect::<Result<Vec<_>>>()
            })
            .collect::<Result<Vec<_>>>()?;
        if vectors.len() != inputs.len() {
            return Err(anyhow!(
                "embedding response count mismatch: expected {}, received {}",
                inputs.len(),
                vectors.len()
            ));
        }
        if vectors.iter().any(|vector| {
            vector.len() != dimensions || vector.iter().any(|value| !value.is_finite())
        }) {
            return Err(anyhow!(
                "embedding response has invalid dimensions or non-finite values"
            ));
        }
        Ok(vectors)
    }

    async fn web_search(
        &self,
        model: &str,
        context_size: &str,
        max_output_tokens: u32,
        query: &str,
    ) -> Result<String> {
        let response: Value = self
            .client
            .responses()
            .create_byot(json!({
                "model": model,
                "input": format!(
                    "Search the web for this query. Return a concise factual answer with source citations: {query}"
                ),
                "tools": [{"type":"web_search", "search_context_size": context_size}],
                "tool_choice": "required",
                "max_output_tokens": max_output_tokens,
                "store": false
            }))
            .await
            .context("run hosted OpenAI web search")?;
        let output = response
            .get("output")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let text = response
            .get("output_text")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| output_text(&output));
        let citations = url_citations(&output);
        if text.trim().is_empty() && citations.is_empty() {
            return Err(anyhow!("web search completed without text or citations"));
        }
        if citations.is_empty() {
            return Ok(text);
        }
        let sources = citations
            .into_iter()
            .map(|(title, url)| format!("- {title}: {url}"))
            .collect::<Vec<_>>()
            .join("\n");
        Ok(if text.trim().is_empty() {
            format!("Sources:\n{sources}")
        } else {
            format!("{text}\n\nSources:\n{sources}")
        })
    }
}

fn encrypted_reasoning_is_unsupported(message: &str) -> bool {
    let message = message.to_ascii_lowercase();
    message.contains("encrypted content")
        && (message.contains("not supported") || message.contains("unsupported"))
}

pub fn output_text(output: &[Value]) -> String {
    let mut parts = Vec::new();
    for item in output {
        if item.get("type").and_then(Value::as_str) != Some("message") {
            continue;
        }
        if let Some(content) = item.get("content").and_then(Value::as_array) {
            for block in content {
                if matches!(
                    block.get("type").and_then(Value::as_str),
                    Some("output_text" | "text")
                ) && let Some(text) = block.get("text").and_then(Value::as_str)
                {
                    parts.push(text);
                }
            }
        }
    }
    parts.join("")
}

fn url_citations(output: &[Value]) -> Vec<(String, String)> {
    let mut citations = Vec::new();
    for item in output {
        let Some(content) = item.get("content").and_then(Value::as_array) else {
            continue;
        };
        for block in content {
            let Some(annotations) = block.get("annotations").and_then(Value::as_array) else {
                continue;
            };
            for annotation in annotations {
                if annotation.get("type").and_then(Value::as_str) != Some("url_citation") {
                    continue;
                }
                let Some(url) = annotation.get("url").and_then(Value::as_str) else {
                    continue;
                };
                let title = annotation
                    .get("title")
                    .and_then(Value::as_str)
                    .filter(|title| !title.trim().is_empty())
                    .unwrap_or(url);
                if !citations.iter().any(|(_, existing)| existing == url) {
                    citations.push((title.to_string(), url.to_string()));
                }
            }
        }
    }
    citations
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_only_assistant_output_text() {
        let output = vec![
            json!({"type":"reasoning","id":"r"}),
            json!({
                "type":"message", "content":[{"type":"output_text","text":"hello"}]
            }),
        ];
        assert_eq!(output_text(&output), "hello");
    }

    #[test]
    fn extracts_and_deduplicates_web_citations() {
        let output = vec![json!({
            "type":"message",
            "content":[{"type":"output_text","text":"answer","annotations":[
                {"type":"url_citation","title":"Example","url":"https://example.com"},
                {"type":"url_citation","title":"Duplicate","url":"https://example.com"}
            ]}]
        })];
        assert_eq!(
            url_citations(&output),
            vec![("Example".to_string(), "https://example.com".to_string())]
        );
    }

    #[test]
    fn recognizes_the_model_capability_error_for_safe_retry() {
        assert!(encrypted_reasoning_is_unsupported(
            "invalid_request_error: Encrypted content is not supported with this model. (param: include)"
        ));
        assert!(!encrypted_reasoning_is_unsupported(
            "invalid_request_error: invalid function schema"
        ));
    }
}
