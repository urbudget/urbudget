//! A model behind the chat completions API that many servers share with OpenAI, at an address
//! the user types: one they run themselves (Ollama, LM Studio, llama.cpp's server, vLLM and the
//! like), sent no key, or another AI service, sent the user's key for it. The servers differ in
//! what else they take, so a request asks only for what they all have: messages, function tools
//! and streaming. Images go as image parts; PDFs can't be read this way, so the model is told
//! one was attached and left out.
//!
//! Some services want what they said beside a reply back with the conversation, and refuse a
//! request without it once tools are used: DeepSeek its `reasoning_content`, Gemini the
//! `extra_content` of each call. Those are kept with the reply and go back only to the service
//! they came from.
use crate::t;
use super::attachments::Kind;
use super::history::Item;
use super::llm::{excerpt, user_text, Call, Credentials, Delta, Failure, FailureKind, Model, Part, Provider, Reply, Request, Sse, Usage};
use serde_json::{json, Value};
use std::net::IpAddr;

/// Ollama's address, shown as an example of what to type.
pub const EXAMPLE: &str = "http://localhost:11434/v1";
/// The same for another AI service.
pub const SERVICE_EXAMPLE: &str = "https://api.example.com/v1";
/// The detail of the failure when an address has no list of models: it's the wrong address, or
/// a service that doesn't list them and has to be told which one to use.
pub const UNLISTED: &str = "no list of models";

/// The addresses worth trying for what the user typed: with `http://` when no scheme is given,
/// without a trailing slash, and the same with `/v1` added (where Ollama, LM Studio and
/// llama.cpp serve the API) when it lacks it.
pub fn addresses(typed: &str) -> Result<Vec<String>, String> {
    tries(typed, "http", EXAMPLE)
}

/// The same for another AI service, which is sent a key and the user's budget: `https://` when no
/// scheme is given, and plain `http://` only for a server on this device or the user's own
/// network. The address of the chat call itself, as some services' pages give it, is cut to its
/// base.
pub fn service_addresses(typed: &str) -> Result<Vec<String>, String> {
    let typed = typed.trim().trim_end_matches('/');
    let typed = typed.strip_suffix("/chat/completions").unwrap_or(typed);
    let out = tries(typed, "https", SERVICE_EXAMPLE)?;
    let near = reqwest::Url::parse(&out[0]).ok().and_then(|u| u.host_str().map(nearby)).unwrap_or(false);
    if near && !typed.contains("://") {
        return tries(typed, "http", SERVICE_EXAMPLE);
    }
    if !near && out[0].starts_with("http://") {
        return Err(t!("Use an address that starts with https://, so your key and your budget can't be read on the way."));
    }
    Ok(out)
}

/// A host on this device or the user's own network, which needn't have a certificate.
fn nearby(host: &str) -> bool {
    match host.trim_matches(['[', ']']).parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Ok(IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
        Err(_) => !host.contains('.') || [".localhost", ".local", ".home.arpa"].iter().any(|end| host.ends_with(end)),
    }
}

/// The host an address is at, which is what the app calls a service the user added.
pub fn service_name(address: &str) -> String {
    let url = reqwest::Url::parse(address).ok();
    let host = url.as_ref().and_then(|u| u.host_str()).unwrap_or(address);
    match url.as_ref().and_then(|u| u.port()) {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    }
}

fn tries(typed: &str, scheme: &str, example: &str) -> Result<Vec<String>, String> {
    let invalid = || t!("Type the server's address, like {example}.", example);
    let mut text = typed.trim().to_owned();
    if text.is_empty() || text.chars().any(char::is_whitespace) {
        return Err(invalid());
    }
    if !text.contains("://") {
        text = format!("{scheme}://{text}");
    }
    let url = reqwest::Url::parse(&text).map_err(|_| invalid())?;
    // Kept in the settings file, so no name and password in it; and nothing a path can't carry.
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none_or(str::is_empty)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid());
    }
    let base = url.as_str().trim_end_matches('/').to_owned();
    let mut out = vec![base.clone()];
    if !base.ends_with("/v1") {
        out.push(format!("{base}/v1"));
    }
    Ok(out)
}

/// The user's message as text, and its images. A PDF is named but not sent.
fn user_message(item: &Item, request: &Request) -> Result<Value, Failure> {
    let Item::User { attachments, .. } = item else { return Ok(Value::Null) };
    let mut shown = item.clone();
    if let Item::User { attachments, .. } = &mut shown {
        attachments.retain(|m| !matches!(m.kind, Kind::Pdf));
    }
    let mut text = user_text(&shown, request.files);
    for meta in attachments.iter().filter(|m| matches!(m.kind, Kind::Pdf)) {
        text.push_str(&format!(
            "\n\nAttachment {} \u{201c}{}\u{201d} is a PDF, which this model can't be sent. Ask for its figures as text or a CSV file if you need them.",
            meta.id, meta.name
        ));
    }
    let images: Vec<_> = attachments.iter().filter(|m| matches!(m.kind, Kind::Image)).collect();
    if images.is_empty() {
        return Ok(json!(text));
    }
    let mut content = vec![json!({ "type": "text", "text": text })];
    for meta in images {
        let data = request.files.base64(&meta.id).map_err(|e| Failure::new(FailureKind::Other, e))?;
        content.push(json!({ "type": "image_url", "image_url": { "url": format!("data:{};base64,{data}", meta.mime) } }));
    }
    Ok(json!(content))
}

/// The conversation as chat messages: the instructions first, a round's text and calls as one
/// assistant message, and each result as a tool message. Some models' templates want the roles
/// to alternate, so text for the user's turn that follows another is joined to it. `service` is
/// the address of the service the user added, whose own records of its replies go back with them.
fn messages(request: &Request, service: Option<&str>) -> Result<Vec<Value>, Failure> {
    let mut out = vec![json!({ "role": "system", "content": request.instructions })];
    let mut said = String::new();
    let mut calls: Vec<Value> = vec![];
    // What the service kept beside the round being put together.
    let mut kept: Option<&Value> = None;
    fn flush(out: &mut Vec<Value>, said: &mut String, calls: &mut Vec<Value>, kept: &mut Option<&Value>) {
        let kept = kept.take();
        if said.is_empty() && calls.is_empty() {
            return;
        }
        let mut message = json!({ "role": "assistant", "content": std::mem::take(said) });
        if let Some(reasoning) = kept.map(|k| &k["reasoning"]).filter(|r| r.is_string()) {
            message["reasoning_content"] = reasoning.clone();
        }
        if !calls.is_empty() {
            for call in calls.iter_mut() {
                let extra = kept.and_then(|k| k["calls"].get(call["id"].as_str().unwrap_or_default())).cloned();
                if let Some(extra) = extra {
                    call["extra_content"] = extra;
                }
            }
            message["tool_calls"] = json!(std::mem::take(calls));
        }
        out.push(message);
    }
    fn user(out: &mut Vec<Value>, content: Value) {
        if let (Some(last), Some(text)) = (out.last_mut().filter(|m| m["role"] == "user"), content.as_str()) {
            if let Some(before) = last["content"].as_str() {
                last["content"] = json!(format!("{before}\n\n{text}"));
                return;
            }
        }
        out.push(json!({ "role": "user", "content": content }));
    }
    for item in request.items {
        match item {
            Item::User { .. } => {
                flush(&mut out, &mut said, &mut calls, &mut kept);
                user(&mut out, user_message(item, request)?);
            }
            Item::Note { text } => {
                flush(&mut out, &mut said, &mut calls, &mut kept);
                user(&mut out, json!(super::llm::reminder(text)));
            }
            Item::Assistant { text } if !text.is_empty() => {
                if !said.is_empty() {
                    said.push_str("\n\n");
                }
                said.push_str(text);
            }
            Item::Call { call_id, name, arguments } => {
                // Servers read earlier calls' arguments as JSON to lay out the conversation.
                let arguments = if serde_json::from_str::<Value>(arguments).is_ok_and(|v| v.is_object()) { arguments.clone() } else { "{}".into() };
                calls.push(json!({ "id": call_id, "type": "function", "function": { "name": name, "arguments": arguments } }));
            }
            Item::Result { call_id, output, .. } => {
                flush(&mut out, &mut said, &mut calls, &mut kept);
                out.push(json!({ "role": "tool", "tool_call_id": call_id, "content": output }));
            }
            // First of its round, so what's still held is the round before.
            Item::Raw { provider, value } if provider == Provider::Custom.records() && service.is_some() && value["service"].as_str() == service => {
                flush(&mut out, &mut said, &mut calls, &mut kept);
                kept = Some(value);
            }
            _ => {}
        }
    }
    flush(&mut out, &mut said, &mut calls, &mut kept);
    Ok(out)
}

/// The address whose own records go with a request: a service's the user added.
fn service(credentials: &Credentials) -> Option<&str> {
    (credentials.provider == Provider::Custom).then_some(credentials.address.as_str())
}

/// A request with the key, where there is one.
fn keyed(request: reqwest::RequestBuilder, credentials: &Credentials) -> reqwest::RequestBuilder {
    if credentials.secret.is_empty() { request } else { request.bearer_auth(&credentials.secret) }
}

fn request_body(request: &Request, service: Option<&str>) -> Result<Value, Failure> {
    let mut body = json!({
        "model": request.model,
        "messages": messages(request, service)?,
        "stream": true,
        "stream_options": { "include_usage": true },
    });
    // The last round gets no tools at all: not every server honours "none".
    if !request.answer_only {
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|s| json!({ "type": "function", "function": { "name": s.name, "description": s.description, "parameters": s.parameters } }))
            .collect();
        body["tools"] = json!(tools);
        body["tool_choice"] = json!("auto");
    }
    Ok(body)
}

pub async fn respond(
    client: &reqwest::Client,
    credentials: &Credentials,
    request: &Request<'_>,
    on_delta: &mut (dyn FnMut(Delta) + Send),
) -> Result<Reply, Failure> {
    let mut body = request_body(request, service(credentials))?;
    match stream(client, credentials, &body, on_delta).await {
        // An older server that doesn't know the usage option is asked again without it.
        Err(f) if f.detail.contains("stream_options") => {
            body.as_object_mut().map(|b| b.remove("stream_options"));
            stream(client, credentials, &body, on_delta).await
        }
        other => other,
    }
}

/// A call as its pieces arrive.
#[derive(Default)]
struct Pending {
    id: String,
    name: String,
    arguments: String,
    /// What the service wants back with the call.
    extra: Value,
}

async fn stream(
    client: &reqwest::Client,
    credentials: &Credentials,
    body: &Value,
    on_delta: &mut (dyn FnMut(Delta) + Send),
) -> Result<Reply, Failure> {
    let address = &credentials.address;
    let mut response = keyed(client.post(format!("{address}/chat/completions")), credentials)
        .header("accept", "text/event-stream")
        .json(body)
        .send()
        .await
        .map_err(|e| not_reached(credentials, e))?;
    let status = response.status().as_u16();
    if !response.status().is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(failure(credentials, status, &text));
    }
    let mut sse = Sse::default();
    let mut think = Think::default();
    let mut text = String::new();
    let mut reasoning = String::new();
    let mut calls: Vec<Pending> = vec![];
    let mut usage = Usage::default();
    let mut finish = String::new();
    let (mut started, mut done) = (false, false);
    fn write(pieces: Vec<(bool, String)>, text: &mut String, on_delta: &mut (dyn FnMut(Delta) + Send)) {
        for (thinking, piece) in pieces {
            if thinking {
                on_delta(Delta::Thinking(&piece));
            } else {
                text.push_str(&piece);
                on_delta(Delta::Text(&piece));
            }
        }
    }
    while let Some(chunk) = response.chunk().await.map_err(Failure::network)? {
        for (_, data) in sse.push(&chunk) {
            if data.trim() == "[DONE]" {
                done = true;
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(&data) else { continue };
            if let Some(e) = v.get("error").filter(|e| !e.is_null()) {
                let message = e["message"].as_str().or(e.as_str()).unwrap_or_default();
                return Err(told(credentials, 0, message));
            }
            if !started {
                started = true;
                on_delta(Delta::Started);
            }
            if v["usage"].is_object() {
                let u = &v["usage"];
                usage = Usage {
                    input: u["prompt_tokens"].as_u64().unwrap_or(0),
                    output: u["completion_tokens"].as_u64().unwrap_or(0),
                    cached: u["prompt_tokens_details"]["cached_tokens"].as_u64().unwrap_or(0),
                };
            }
            let Some(choice) = v["choices"].get(0) else { continue };
            let d = &choice["delta"];
            // Servers that read a reasoning model's thinking out of its text send it apart.
            if let Some(thought) = d["reasoning_content"].as_str().or(d["reasoning"].as_str()).filter(|r| !r.is_empty()) {
                on_delta(Delta::Thinking(thought));
            }
            reasoning.push_str(d["reasoning_content"].as_str().unwrap_or_default());
            if let Some(piece) = d["content"].as_str() {
                write(think.push(piece), &mut text, on_delta);
            }
            for c in d["tool_calls"].as_array().map(Vec::as_slice).unwrap_or_default() {
                let id = c["id"].as_str().unwrap_or_default();
                let mut slot = c["index"].as_u64().map_or(calls.len().saturating_sub(1), |i| i as usize);
                // Some servers send each whole call on its own at index 0; a new id is a new call.
                if !id.is_empty() && calls.get(slot).is_some_and(|k| !k.id.is_empty() && k.id != id) {
                    slot = calls.iter().position(|k| k.id == id).unwrap_or(calls.len());
                }
                while calls.len() <= slot {
                    calls.push(Pending::default());
                }
                let call = &mut calls[slot];
                if !id.is_empty() {
                    call.id = id.to_owned();
                }
                if let Some(name) = c["function"]["name"].as_str().filter(|n| !n.is_empty()) {
                    call.name = name.to_owned();
                }
                if c["extra_content"].is_object() {
                    call.extra = c["extra_content"].clone();
                }
                // Most servers stream the arguments as text; a few send them as an object.
                match &c["function"]["arguments"] {
                    Value::String(piece) => {
                        call.arguments.push_str(piece);
                        on_delta(Delta::Arguments(piece));
                    }
                    Value::Object(_) => call.arguments = c["function"]["arguments"].to_string(),
                    _ => {}
                }
            }
            if let Some(reason) = choice["finish_reason"].as_str() {
                finish = reason.to_owned();
            }
        }
    }
    write(think.finish(), &mut text, on_delta);
    if !done && finish.is_empty() {
        return Err(Failure::new(FailureKind::Busy, t!("The connection closed before the reply finished. Try again.")));
    }
    let mut reply = Reply { usage, cut: finish == "length", ..Reply::default() };
    calls.retain(|c| !c.name.is_empty());
    for call in calls.iter_mut().filter(|c| c.id.is_empty()) {
        call.id = super::new_id("call");
    }
    let said = !text.trim().is_empty();
    if let Some(address) = service(credentials).filter(|_| said || !calls.is_empty()) {
        let extras: serde_json::Map<String, Value> =
            calls.iter_mut().filter(|c| c.extra.is_object()).map(|c| (c.id.clone(), c.extra.take())).collect();
        if !reasoning.is_empty() || !extras.is_empty() {
            let mut kept = json!({ "service": address, "calls": extras });
            if !reasoning.is_empty() {
                kept["reasoning"] = json!(reasoning);
            }
            reply.parts.push(Part::Raw(kept));
        }
    }
    if said {
        reply.parts.push(Part::Text(text.trim().to_owned()));
    }
    for call in calls {
        reply.parts.push(Part::Call(Call {
            call_id: call.id,
            name: call.name,
            arguments: if call.arguments.trim().is_empty() { "{}".into() } else { call.arguments },
        }));
    }
    if reply.parts.is_empty() && !reply.cut {
        return Err(Failure::new(FailureKind::Other, t!("The model sent an empty reply. Try again, or choose another model in Settings.")));
    }
    Ok(reply)
}

/// Splits `<think>…</think>` at the start of a reply off as thinking, for servers that leave a
/// reasoning model's thinking in its text. Each piece comes back marked as thinking or not.
#[derive(Default)]
struct Think {
    state: ThinkState,
    held: String,
}
#[derive(Default, PartialEq)]
enum ThinkState {
    /// Nothing but what could be the opening tag has arrived.
    #[default]
    Start,
    Inside,
    Outside,
}
impl Think {
    const OPEN: &str = "<think>";
    const CLOSE: &str = "</think>";

    fn push(&mut self, piece: &str) -> Vec<(bool, String)> {
        let mut out = vec![];
        self.held.push_str(piece);
        loop {
            match self.state {
                ThinkState::Outside => {
                    if !self.held.is_empty() {
                        out.push((false, std::mem::take(&mut self.held)));
                    }
                    return out;
                }
                ThinkState::Start => {
                    let start = self.held.trim_start();
                    if let Some(rest) = start.strip_prefix(Self::OPEN) {
                        self.held = rest.to_owned();
                        self.state = ThinkState::Inside;
                    } else if Self::OPEN.starts_with(start) {
                        return out;
                    } else {
                        self.state = ThinkState::Outside;
                    }
                }
                ThinkState::Inside => {
                    if let Some(at) = self.held.find(Self::CLOSE) {
                        let rest = self.held[at + Self::CLOSE.len()..].trim_start().to_owned();
                        self.held.truncate(at);
                        if !self.held.is_empty() {
                            out.push((true, std::mem::take(&mut self.held)));
                        }
                        self.held = rest;
                        self.state = ThinkState::Outside;
                        continue;
                    }
                    // What could be the start of the closing tag waits for the next piece.
                    let keep = (1..Self::CLOSE.len()).rev().find(|n| self.held.ends_with(&Self::CLOSE[..*n])).unwrap_or(0);
                    let cut = self.held.len() - keep;
                    if cut > 0 {
                        out.push((true, self.held[..cut].to_owned()));
                        self.held.drain(..cut);
                    }
                    return out;
                }
            }
        }
    }

    /// What was held back when the reply ends.
    fn finish(&mut self) -> Vec<(bool, String)> {
        let held = std::mem::take(&mut self.held);
        if held.is_empty() { vec![] } else { vec![(self.state == ThinkState::Inside, held)] }
    }
}

fn not_reached(credentials: &Credentials, e: reqwest::Error) -> Failure {
    let address = &credentials.address;
    if !e.is_connect() {
        Failure::network(e)
    } else if credentials.provider == Provider::Custom {
        Failure::new(FailureKind::Busy, t!("Couldn't reach {address}. Check the address and your internet connection.", address))
    } else {
        Failure::new(FailureKind::Busy, t!("Couldn't reach the model server at {address}. Check that it's running.", address))
    }
}

fn failure(credentials: &Credentials, status: u16, body: &str) -> Failure {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let e = &v["error"];
    let message = e["message"]
        .as_str()
        .or(e.as_str())
        .or(v["message"].as_str())
        .or(v["detail"].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| excerpt(body));
    told(credentials, status, &message)
}

fn told(credentials: &Credentials, status: u16, message: &str) -> Failure {
    match service(credentials) {
        Some(address) => classify_service(&service_name(address), status, message),
        None => classify(status, message),
    }
}

/// The same for another AI service, which has a key, a bill and limits that a server of the
/// user's own doesn't. What's wrong with the model or the conversation reads the same.
fn classify_service(service: &str, status: u16, message: &str) -> Failure {
    use FailureKind::*;
    let about = message.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|w| about.contains(w));
    let read = classify(status, message);
    let detail = if message.is_empty() { format!("HTTP {status}") } else { message.to_owned() };
    let answer = || t!("{service} couldn't answer: {message}", service, message = detail);
    let bad_key = says(&["api key", "api_key", "apikey"]) && says(&["invalid", "not valid", "incorrect", "missing"]);
    let (kind, text) = if status == 401 || bad_key {
        (SignIn, t!("{service} didn't accept the API key. Check it in Settings.", service))
    } else if status == 402 || (status == 429 && says(&["quota", "credit", "balance", "billing"])) {
        (Limit, answer())
    } else if status == 403 {
        (NotEligible, answer())
    } else if status == 429 {
        (Limit, t!("Too many requests right now. Wait a minute and try again."))
    } else if read.kind == Full {
        (Full, t!("This conversation has grown too long for the model. Carry on in a new one."))
    } else if status >= 500 && matches!(read.kind, Busy | Other) {
        (Busy, t!("{service} is busy right now. Try again in a moment.", service))
    } else if read.kind == Other {
        (Other, answer())
    } else {
        (read.kind, read.message)
    };
    Failure { kind, message: text, detail: message.to_owned() }
}

/// Turns a server's error into something the panel can act on. The servers word their errors
/// differently, so this goes by what the message says.
fn classify(status: u16, message: &str) -> Failure {
    use FailureKind::*;
    let about = message.to_lowercase();
    let unsupported = about.contains("not support") || about.contains("unsupported");
    let (kind, text) = if about.contains("context") && ["exceed", "too long", "too large", "overflow", "length", "size"].iter().any(|x| about.contains(x)) {
        (Full, t!("This conversation no longer fits what the model can read. Carry on in a new one, or give the model a longer context on its server."))
    } else if unsupported && about.contains("tool") {
        (Unsupported, t!("This model can't use tools, which the assistant needs. Choose another model in Settings."))
    } else if (unsupported && (about.contains("image") || about.contains("vision"))) || about.contains("mmproj") {
        (Unsupported, t!("This model can't read images. Remove the image, or choose a model that can."))
    } else if status == 404 || (about.contains("model") && about.contains("not found")) {
        (Model, t!("The server doesn't have that model. Choose another model in Settings."))
    } else if status == 429 || status == 503 {
        (Busy, t!("The model server is busy. Try again in a moment."))
    } else if message.is_empty() {
        (Other, t!("The model server couldn't answer."))
    } else {
        (Other, t!("The model server couldn't answer: {message}", message))
    };
    Failure { kind, message: text, detail: message.to_owned() }
}

/// The server's models, without those that only make embeddings.
pub async fn models(client: &reqwest::Client, credentials: &Credentials) -> Result<Vec<Model>, Failure> {
    let address = &credentials.address;
    let response = keyed(client.get(format!("{address}/models")), credentials).send().await.map_err(|e| not_reached(credentials, e))?;
    let status = response.status().as_u16();
    let text = response.text().await.unwrap_or_default();
    let unreadable = || match credentials.provider {
        Provider::Custom => unlisted(address),
        _ => Failure::new(FailureKind::Other, t!("{address} didn't answer like a model server. Check the address.", address)),
    };
    // Nothing there: the address is wrong, not the model.
    if matches!(status, 300..=399 | 404 | 405) {
        return Err(unreadable());
    }
    if !(200..300).contains(&status) {
        return Err(failure(credentials, status, &text));
    }
    let v: Value = serde_json::from_str(&text).map_err(|_| unreadable())?;
    // Most services put the list under "data"; a few answer with the list itself.
    let list = v["data"].as_array().or(v.as_array()).ok_or_else(unreadable)?;
    let out: Vec<Model> = list
        .iter()
        .filter_map(|m| m["id"].as_str())
        .filter(|id| !id.to_lowercase().contains("embed"))
        .map(|id| Model { id: id.into(), name: id.into() })
        .collect();
    if out.is_empty() && credentials.provider == Provider::Custom {
        return Err(unlisted(address));
    }
    if out.is_empty() {
        return Err(Failure::new(FailureKind::Model, t!("The server at {address} has no models yet. Download one in it, then try again.", address)));
    }
    Ok(out)
}

fn unlisted(address: &str) -> Failure {
    let message = t!("Couldn't find a list of models at {address}. Check the address, or type the model's name too.", address);
    Failure { detail: UNLISTED.into(), ..Failure::new(FailureKind::Model, message) }
}

/// Asks a model the user named for a word, to know that the address, the key and the name are
/// right where a service doesn't list its models, or lists others.
pub async fn answers(client: &reqwest::Client, credentials: &Credentials, model: &str) -> Result<(), Failure> {
    let address = &credentials.address;
    let body = json!({ "model": model, "messages": [{ "role": "user", "content": "Say OK." }], "max_tokens": 16 });
    let response = keyed(client.post(format!("{address}/chat/completions")), credentials)
        .json(&body)
        .send()
        .await
        .map_err(|e| not_reached(credentials, e))?;
    let status = response.status().as_u16();
    let text = response.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        let refused = failure(credentials, status, &text);
        // Nothing there, rather than no such model.
        if status == 404 && !refused.detail.to_lowercase().contains("model") {
            return Err(Failure::new(FailureKind::Other, t!("{address} didn't answer like a model server. Check the address.", address)));
        }
        // The newest models want another name for the limit: it read the request, so it's there.
        return if refused.detail.contains("max_tokens") { Ok(()) } else { Err(refused) };
    }
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if v["choices"].is_array() { Ok(()) } else { Err(unlisted(address)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::attachments::{Files, Meta};
    use crate::assistant::tools::specs;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    fn user(text: &str) -> Item {
        Item::User { text: text.into(), attachments: vec![], context: String::new(), at: String::new(), import: None, sent_with: None }
    }

    #[test]
    fn addresses_get_a_scheme_and_a_v1_to_try() {
        assert_eq!(addresses(" localhost:11434/ ").unwrap(), ["http://localhost:11434", "http://localhost:11434/v1"]);
        assert_eq!(addresses("http://192.168.1.20:1234/v1").unwrap(), ["http://192.168.1.20:1234/v1"]);
        assert_eq!(addresses("https://models.home.arpa/api").unwrap(), ["https://models.home.arpa/api", "https://models.home.arpa/api/v1"]);
        for wrong in ["", "ftp://host", "http://user:pass@host", "http://host/?key=1", "local host"] {
            assert!(addresses(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_round_is_one_assistant_message_and_results_are_tool_messages() {
        let items = vec![
            user("How much on food?"),
            Item::Assistant { text: "Looking.".into() },
            Item::Call { call_id: "c1".into(), name: "get_month".into(), arguments: "{\"month\":\"2026-11\"}".into() },
            Item::Call { call_id: "c2".into(), name: "get_month".into(), arguments: "not json".into() },
            Item::Result { call_id: "c1".into(), output: "{}".into(), step: String::new(), failed: false, proposal: None },
            Item::Result { call_id: "c2".into(), output: "bad".into(), step: String::new(), failed: true, proposal: None },
            Item::Raw { provider: "openai".into(), value: json!({ "type": "reasoning" }) },
            Item::Note { text: "Answer now.".into() },
            Item::Assistant { text: "You spent 120.".into() },
            user("Thanks"),
            Item::Note { text: "Today is Sunday.".into() },
        ];
        let files = Files::empty();
        let tools = specs();
        let request = Request { model: "m", instructions: "Be brief.", items: &items, files: &files, tools: &tools, answer_only: false, kept: true };
        let m = messages(&request, None).unwrap();
        let roles: Vec<&str> = m.iter().map(|x| x["role"].as_str().unwrap()).collect();
        assert_eq!(roles, ["system", "user", "assistant", "tool", "tool", "user", "assistant", "user"]);
        assert_eq!(m[2]["content"], "Looking.");
        assert_eq!(m[2]["tool_calls"][1]["function"]["arguments"], "{}");
        assert_eq!(m[3]["tool_call_id"], "c1");
        assert_eq!(m[7]["content"], "Thanks\n\n<system-reminder>\nToday is Sunday.\n</system-reminder>");
        let body = request_body(&request, None).unwrap();
        assert_eq!(body["tools"][0]["type"], "function");
        let last = Request { answer_only: true, ..request };
        assert!(request_body(&last, None).unwrap().get("tools").is_none());
    }

    #[test]
    fn a_pdf_is_named_but_not_sent() {
        let pdf = Meta { id: "a_1".into(), name: "statement.pdf".into(), mime: "application/pdf".into(), size: 10, kind: Kind::Pdf };
        let item = Item::User { text: "What's in it?".into(), attachments: vec![pdf], context: String::new(), at: String::new(), import: None, sent_with: None };
        let files = Files::empty();
        let request = Request { model: "m", instructions: "", items: std::slice::from_ref(&item), files: &files, tools: &[], answer_only: false, kept: true };
        let text = user_message(&item, &request).unwrap();
        let text = text.as_str().unwrap();
        assert!(text.starts_with("What's in it?") && text.contains("“statement.pdf” is a PDF, which this model can't be sent"), "{text}");
    }

    #[test]
    fn thinking_left_in_the_text_is_split_off() {
        let mut think = Think::default();
        let mut got = vec![];
        for piece in ["  <th", "ink>Let me", " add it up.</th", "ink>\n\nYou spent ", "120."] {
            got.extend(think.push(piece));
        }
        got.extend(think.finish());
        let thinking: String = got.iter().filter(|(t, _)| *t).map(|(_, s)| s.as_str()).collect();
        let text: String = got.iter().filter(|(t, _)| !*t).map(|(_, s)| s.as_str()).collect();
        assert_eq!((thinking.as_str(), text.as_str()), ("Let me add it up.", "You spent 120."));
        let mut plain = Think::default();
        let mut got = plain.push("<b>Hi</b>");
        got.extend(plain.finish());
        assert_eq!(got, [(false, "<b>Hi</b>".to_string())]);
    }

    #[test]
    fn a_service_is_sent_a_key_only_over_https_or_nearby() {
        assert_eq!(service_addresses("api.example.com").unwrap(), ["https://api.example.com", "https://api.example.com/v1"]);
        assert_eq!(service_addresses(" https://api.example.com/v1/chat/completions/ ").unwrap(), ["https://api.example.com/v1"]);
        assert_eq!(service_addresses("https://example.com/openai/v1").unwrap(), ["https://example.com/openai/v1"]);
        for near in ["localhost:4000", "192.168.1.20:4000", "10.0.0.2", "mac.local:8000", "server"] {
            assert!(service_addresses(near).unwrap()[0].starts_with("http://"), "{near}");
        }
        for far in ["http://api.example.com/v1", "http://8.8.8.8/v1", "http://localhost.example.com"] {
            assert!(service_addresses(far).unwrap_err().contains("https://"), "{far}");
        }
        assert!(service_addresses("").is_err() && service_addresses("https://user:pass@example.com").is_err());
        assert_eq!((service_name("https://api.example.com/v1"), service_name("http://localhost:4000")), ("api.example.com".into(), "localhost:4000".into()));
    }

    #[test]
    fn a_service_s_errors_name_it_and_what_to_do() {
        let told = |status, message| {
            let f = classify_service("api.example.com", status, message);
            (f.kind, f.message)
        };
        assert_eq!(told(401, "").0, FailureKind::SignIn);
        assert_eq!(told(400, "API key not valid. Please pass a valid API key."), (FailureKind::SignIn, "api.example.com didn't accept the API key. Check it in Settings.".into()));
        assert_eq!(told(402, "Insufficient Balance"), (FailureKind::Limit, "api.example.com couldn't answer: Insufficient Balance".into()));
        assert_eq!(told(429, "You exceeded your current quota").1, "api.example.com couldn't answer: You exceeded your current quota");
        assert_eq!(told(429, "slow down"), (FailureKind::Limit, "Too many requests right now. Wait a minute and try again.".into()));
        assert_eq!(told(502, "").0, FailureKind::Busy);
        assert_eq!(told(400, "maximum context length is 8192 tokens").0, FailureKind::Full);
        assert_eq!(told(400, "this model does not support tools").0, FailureKind::Unsupported);
        assert_eq!(told(404, "The model `x` does not exist").0, FailureKind::Model);
        assert_eq!(told(418, "").1, "api.example.com couldn't answer: HTTP 418");
    }

    /// DeepSeek refuses a request with tools that leaves its reasoning out, and Gemini one that
    /// leaves out a call's signature; another service may refuse them as fields it doesn't know.
    #[test]
    fn what_a_service_keeps_beside_a_reply_goes_back_to_it_alone() {
        let (address, server) = serve(sse(&[
            json!({ "choices": [{ "index": 0, "delta": { "reasoning_content": "Food is " } }] }),
            json!({ "choices": [{ "index": 0, "delta": { "reasoning_content": "a category." } }] }),
            json!({ "choices": [{ "index": 0, "delta": { "content": "Looking." } }] }),
            json!({ "choices": [{ "index": 0, "delta": { "tool_calls": [{ "index": 0, "id": "c1", "function": { "name": "get_month", "arguments": "{}" }, "extra_content": { "google": { "thought_signature": "sig" } } }] } }] }),
            json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "tool_calls" }] }),
        ]));
        let files = Files::empty();
        let first = [user("Food?")];
        let request = Request { model: "m", instructions: "", items: &first, files: &files, tools: &[], answer_only: false, kept: true };
        let credentials = Credentials { provider: Provider::Custom, secret: "key-1".into(), address: address.clone() };
        let reply = crate::block_on(respond(&reqwest::Client::new(), &credentials, &request, &mut |_| {})).unwrap();
        assert!(server.join().unwrap().to_lowercase().contains("authorization: bearer key-1"));
        let mut items = first.to_vec();
        for part in reply.parts {
            items.push(match part {
                Part::Raw(value) => Item::Raw { provider: Provider::Custom.records().into(), value },
                Part::Text(text) => Item::Assistant { text },
                Part::Call(c) => Item::Call { call_id: c.call_id, name: c.name, arguments: c.arguments },
            });
        }
        items.push(Item::Result { call_id: "c1".into(), output: "{}".into(), step: String::new(), failed: false, proposal: None });
        items.push(Item::Assistant { text: "You spent 120.".into() });
        let request = Request { items: &items, ..request };
        let back = messages(&request, Some(&address)).unwrap();
        assert_eq!(back[2]["reasoning_content"], "Food is a category.");
        assert_eq!(back[2]["tool_calls"][0]["extra_content"]["google"]["thought_signature"], "sig");
        assert_eq!((back[2]["content"].as_str(), back[4].get("reasoning_content")), (Some("Looking."), None));
        for other in [None, Some("https://api.example.com/v1")] {
            let sent = json!(messages(&request, other).unwrap()).to_string();
            assert!(!sent.contains("reasoning_content") && !sent.contains("sig"), "{sent}");
        }
    }

    #[test]
    fn errors_are_told_apart_by_what_they_say() {
        let kind = |status, message| classify(status, message).kind;
        assert_eq!(kind(400, "registry.ollama.ai/library/gemma3:4b does not support tools"), FailureKind::Unsupported);
        assert_eq!(kind(400, "the request exceeds the available context size, try increasing it"), FailureKind::Full);
        assert_eq!(kind(404, "model \"qwen3:32b\" not found, try pulling it first"), FailureKind::Model);
        assert_eq!(kind(500, "image input is not supported - hint: you may need to provide the mmproj"), FailureKind::Unsupported);
        assert_eq!(kind(503, "Loading model"), FailureKind::Busy);
        assert_eq!(kind(500, "boom"), FailureKind::Other);
    }

    /// A server that answers one request with `answer` and hands back what it was sent.
    fn serve(answer: String) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let address = format!("http://{}/v1", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
            let mut reader = BufReader::new(&mut stream);
            let (mut length, mut head) = (0, String::new());
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" { break; }
                if let Some(value) = line.to_lowercase().strip_prefix("content-length:") { length = value.trim().parse().unwrap(); }
                head.push_str(&line);
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            stream.write_all(answer.as_bytes()).unwrap();
            format!("{head}\r\n{}", String::from_utf8(body).unwrap())
        });
        (address, handle)
    }
    fn sse(events: &[Value]) -> String {
        let body: String = events.iter().map(|e| format!("data: {e}\n\n")).collect::<String>() + "data: [DONE]\n\n";
        format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }

    #[test]
    fn a_streamed_reply_brings_its_text_thinking_calls_and_usage() {
        let chunk = |delta: Value| json!({ "choices": [{ "index": 0, "delta": delta, "finish_reason": null }] });
        let (address, server) = serve(sse(&[
            chunk(json!({ "role": "assistant", "reasoning_content": "Food is a category." })),
            chunk(json!({ "content": "Checking " })),
            chunk(json!({ "content": "November." })),
            // Ollama's way: each whole call at index 0, told apart by its id.
            chunk(json!({ "tool_calls": [{ "index": 0, "id": "call_a", "type": "function", "function": { "name": "get_month", "arguments": "{\"month\":\"2026-11\"}" } }] })),
            chunk(json!({ "tool_calls": [{ "index": 0, "id": "call_b", "type": "function", "function": { "name": "list_categories", "arguments": "" } }] })),
            // The OpenAI way: the first piece has the id, the rest only the index.
            chunk(json!({ "tool_calls": [{ "index": 2, "id": "call_c", "function": { "name": "find_transactions", "arguments": "{\"payee\":" } }] })),
            chunk(json!({ "tool_calls": [{ "index": 2, "function": { "arguments": "\"Lulu\"}" } }] })),
            json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "tool_calls" }] }),
            json!({ "choices": [], "usage": { "prompt_tokens": 9000, "completion_tokens": 40, "prompt_tokens_details": { "cached_tokens": 8000 } } }),
        ]));
        let items = vec![user("Food this month?")];
        let files = Files::empty();
        let tools = specs();
        let request = Request { model: "qwen3:32b", instructions: "Be brief.", items: &items, files: &files, tools: &tools, answer_only: false, kept: true };
        let credentials = Credentials { provider: super::super::llm::Provider::Local, secret: String::new(), address };
        let (mut shown, mut thought) = (String::new(), String::new());
        let reply = crate::block_on(respond(&reqwest::Client::new(), &credentials, &request, &mut |d| match d {
            Delta::Text(t) => shown.push_str(t),
            Delta::Thinking(t) => thought.push_str(t),
            _ => {}
        }))
        .unwrap();
        let sent = server.join().unwrap();
        assert!(sent.starts_with("POST /v1/chat/completions"), "{sent}");
        assert!(!sent.to_lowercase().contains("authorization"));
        assert!(sent.contains("\"model\":\"qwen3:32b\"") && sent.contains("\"include_usage\":true"));
        assert_eq!((shown.as_str(), thought.as_str()), ("Checking November.", "Food is a category."));
        assert_eq!(reply.parts[0], Part::Text("Checking November.".into()));
        let calls: Vec<(&str, &str, &str)> = reply.parts[1..]
            .iter()
            .map(|p| match p { Part::Call(c) => (c.call_id.as_str(), c.name.as_str(), c.arguments.as_str()), _ => panic!("{p:?}") })
            .collect();
        assert_eq!(calls, [
            ("call_a", "get_month", "{\"month\":\"2026-11\"}"),
            ("call_b", "list_categories", "{}"),
            ("call_c", "find_transactions", "{\"payee\":\"Lulu\"}"),
        ]);
        assert_eq!((reply.usage.input, reply.usage.output, reply.usage.cached, reply.cut), (9000, 40, 8000, false));
    }

    #[test]
    fn the_model_list_leaves_out_embedding_models_and_a_refused_server_says_so() {
        let list = json!({ "object": "list", "data": [{ "id": "qwen3:32b" }, { "id": "nomic-embed-text:latest" }, { "id": "gpt-oss:20b" }] }).to_string();
        let (address, server) = serve(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{list}", list.len()));
        let credentials = Credentials { provider: super::super::llm::Provider::Local, secret: String::new(), address };
        let listed = crate::block_on(models(&reqwest::Client::new(), &credentials)).unwrap();
        assert!(server.join().unwrap().starts_with("GET /v1/models"));
        assert_eq!(listed.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["qwen3:32b", "gpt-oss:20b"]);

        let closed = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let address = format!("http://{}/v1", closed.local_addr().unwrap());
        drop(closed);
        let credentials = Credentials { address: address.clone(), ..credentials };
        let refused = crate::block_on(models(&reqwest::Client::new(), &credentials)).unwrap_err();
        assert_eq!(refused.kind, FailureKind::Busy);
        assert!(refused.message.contains(&address), "{}", refused.message);
    }
}
