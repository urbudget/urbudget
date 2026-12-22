//! Authenticated transport for opaque pages. The caller owns the keys, database,
//! user commands and replay. This crate cannot depend on the budget engine.
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
type Result<T> = std::result::Result<T, String>;

/// Recursive key sorting matches the Worker protocol fixture. Integer counters are strings.
pub fn canonical(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<_, _> = map.iter().collect();
            format!(
                "{{{}}}",
                sorted
                    .into_iter()
                    .map(|(k, v)| format!("{}:{}", json!(k), canonical(v)))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        }
        Value::Array(items) => format!(
            "[{}]",
            items.iter().map(canonical).collect::<Vec<_>>().join(",")
        ),
        _ => value.to_string(),
    }
}
pub fn string(value: &Value, field: &str) -> Result<String> {
    value[field]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("Sync response is missing {field}."))
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Payload {
    pub format: String,
    pub sha256: Option<String>,
    pub length: u64,
    pub meta: String,
    pub context: Value,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Access {
    pub role: String,
    pub grant: String,
    pub write_revision: u64,
    pub roster: u64,
    pub epoch: u64,
    pub rotating: u8,
    pub sealed: String,
    pub owner_key: String,
    pub key_id: String,
    /// The stamp of this account's own record beside the budget.
    #[serde(default)]
    pub personal: u64,
    /// One for each time the budget changed hands since this grant.
    #[serde(default)]
    pub introductions: Vec<Introduction>,
}
/// The envelope the earlier owner sealed when handing the budget over. It names the next owner.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Introduction {
    pub epoch: u64,
    pub sealed: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct Head {
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub access: Option<Access>,
    /// Independent of owner, encryption generation and restored incarnation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_uid: Option<String>,
    pub budget_id: String,
    pub incarnation: String,
    pub version: String,
    pub key_generation: String,
    pub state: String,
    pub payload: Option<Payload>,
    pub updated_sequence: String,
    pub updated_at: String,
    pub deleted_at: Option<String>,
    pub retained_until: Option<String>,
    pub device: String,
    /// On a head the account's move to protocol 2 seeded: where it started. Absent from a
    /// Worker older than this field.
    #[serde(default)]
    pub legacy: Option<LegacyOrigin>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LegacyOrigin {
    pub incarnation: String,
    pub revision: String,
}
/// Sent with each catalog request: whether this device holds the account's key ("1") or asks
/// while locked ("0"). The server lists a device among the account's devices on the first, and a
/// device a reset cut off stays out of the list until then. Apps from before this say neither.
pub const HELD: &str = "X-Sync-Unlocked";
pub fn held_value(held: bool) -> &'static str {
    if held {
        "1"
    } else {
        "0"
    }
}

pub trait Authentication {
    fn request(&self, method: Method, path: &str) -> Result<reqwest::RequestBuilder>;
    fn check(&self) -> Result<()>;
    fn failure(
        &self,
        response: reqwest::Response,
    ) -> impl std::future::Future<Output = String> + Send;
}

pub struct Client<A> {
    pub auth: A,
    pub installation: String,
}

/// Borrowed from an immutable installation outbox slot, including during retries.
pub struct Mutation<'a> {
    pub sequence: &'a str,
    pub digest: &'a str,
    pub manifest: &'a Value,
    pub payload: &'a [u8],
    pub operation_id: &'a str,
}

impl Mutation<'_> {
    pub fn verify(&self, account: &str, receipt: &Value) -> Result<()> {
        if receipt["sequence"] != self.sequence
            || receipt["digest"] != self.digest
            || receipt["operationId"] != self.operation_id
            || receipt["accountId"] != account
            || receipt["kind"] != self.manifest["kind"]
            || !matches!(
                receipt["outcome"].as_str(),
                Some("accepted" | "rejected" | "cancelled" | "expired")
            )
        {
            return Err(
                "The sync receipt does not match this installation's pending operation.".into(),
            );
        }

        Ok(())
    }
}

impl<A: Authentication> Client<A> {
    pub fn request(&self, method: Method, path: &str) -> Result<reqwest::RequestBuilder> {
        Ok(self
            .auth
            .request(method, path)?
            .header("X-Sync-Resources", "1")
            .header("X-Sync-Installation", &self.installation))
    }
    pub async fn response(&self, request: reqwest::RequestBuilder) -> Result<reqwest::Response> {
        let response = request
            .send()
            .await
            .map_err(|_| "OFFLINE: Sync will retry when a connection is available.".to_owned())?;
        self.auth.check()?;
        if response.status().is_success() {
            return Ok(response);
        }
        Err(self.auth.failure(response).await)
    }
    pub async fn json(&self, method: Method, path: &str, body: Option<Value>) -> Result<Value> {
        let mut request = self.request(method, path)?;
        if let Some(body) = body {
            request = request.json(&body);
        }
        let value = self
            .response(request)
            .await?
            .json()
            .await
            .map_err(|e| format!("Unreadable sync response: {e}"))?;
        self.auth.check()?;
        Ok(value)
    }
    pub fn scoped(
        &self,
        method: Method,
        path: &str,
        bootstrap: &Value,
    ) -> Result<reqwest::RequestBuilder> {
        Ok(self
            .request(method, path)?
            .header("X-Sync-Generation", string(bootstrap, "keyGeneration")?)
            .header("X-Sync-Epoch", string(bootstrap, "catalogEpoch")?))
    }
    /// `held`: this device has the account's key, said to the server with each catalog request
    /// ([`HELD`]).
    pub async fn catalog(&self, bootstrap: &Value, held: bool) -> Result<Value> {
        self.response(
            self.scoped(Method::GET, "/catalog/snapshot", bootstrap)?
                .header(HELD, held_value(held)),
        )
        .await?
        .json()
        .await
        .map_err(|e| e.to_string())
    }
    pub async fn page(
        &self,
        bootstrap: &Value,
        head: &Head,
        at: Option<&str>,
    ) -> Result<(Payload, Vec<u8>)> {
        let request = self
            .scoped(
                Method::GET,
                &format!("/budgets/{}/content", head.budget_id),
                bootstrap,
            )?
            .query(&[
                ("incarnation", &head.incarnation),
                ("version", &head.version),
            ]);
        let request = if let Some(page) = at {
            request.query(&[("at", page)])
        } else {
            request
        };
        let response = self.response(request).await?;
        let described = response
            .headers()
            .get("X-Sync-Payload")
            .and_then(|v| v.to_str().ok())
            .ok_or("The server did not identify its encrypted payload.")?;
        let descriptor: Payload = serde_json::from_str(described).map_err(|e| e.to_string())?;
        if at.is_none() && head.payload.as_ref() != Some(&descriptor) {
            return Err("The encrypted content changed during download; retry sync.".into());
        }
        const LIMIT: u64 = 50 * 1024 * 1024;
        if descriptor.length > LIMIT || response.content_length().is_some_and(|n| n > LIMIT) {
            return Err("The sync payload exceeds the download limit.".into());
        }
        let mut response = response;
        let mut bytes = Vec::with_capacity(descriptor.length as usize);
        while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
            append_chunk(&mut bytes, descriptor.length as usize, &chunk)?;
        }
        self.auth.check()?;
        if bytes.len() as u64 != descriptor.length {
            return Err("Incomplete encrypted sync payload.".into());
        }
        Ok((descriptor, bytes))
    }

    pub async fn prepare(&self, slot: &Mutation<'_>, device: &str) -> Result<Value> {
        let mut response = self
            .json(
                Method::POST,
                &format!("/mutations/{}/prepare", slot.sequence),
                Some(slot.manifest.clone()),
            )
            .await;
        if response
            .as_ref()
            .is_err_and(|e| e.starts_with("installation_required:"))
        {
            self.json(
                Method::POST,
                "/installations",
                Some(json!({"installationId":self.installation,"device":device})),
            )
            .await?;
            response = self
                .json(
                    Method::POST,
                    &format!("/mutations/{}/prepare", slot.sequence),
                    Some(slot.manifest.clone()),
                )
                .await;
        }
        match response {
            Err(error)
                if matches!(
                    error.split(':').next(),
                    Some("invalid_manifest" | "too_large" | "invalid_body")
                ) =>
            {
                // A server-authenticated cancellation, never a guessed sequence advance.
                // The invalid immutable candidate is discarded; saved edits remain dirty.
                self.json(
                    Method::POST,
                    &format!("/mutations/{}/cancel", slot.sequence),
                    Some(json!({"digest":slot.digest,"manifest":slot.manifest})),
                )
                .await
            }
            other => other,
        }
    }
    pub async fn finish(&self, slot: &Mutation<'_>, prepared: &Value) -> Result<Value> {
        Ok(if prepared["state"] == "terminal" {
            prepared["receipt"].clone()
        } else {
            if prepared["digest"] != slot.digest || prepared["sequence"] != slot.sequence {
                return Err("The server prepared a different sync operation.".into());
            }
            if slot.manifest.get("payload").is_some() && prepared["blobReady"] != true {
                let request = self
                    .request(Method::PUT, &format!("/mutations/{}/blob", slot.sequence))?
                    .header("X-Sync-Digest", slot.digest)
                    .header("Content-Type", "application/octet-stream")
                    .body(slot.payload.to_vec());
                self.response(request).await?;
            }
            let terminal = self
                .json(
                    Method::POST,
                    &format!("/mutations/{}/commit", slot.sequence),
                    Some(json!({"digest":slot.digest})),
                )
                .await?;
            if terminal["state"] != "terminal" {
                return Err("Sync has not confirmed this operation yet.".into());
            }
            terminal["receipt"].clone()
        })
    }
    pub async fn receipts(&self, head: &Head, bootstrap: &Value, ids: &[&Value]) -> Result<Value> {
        let request = self
            .scoped(
                Method::POST,
                &format!("/budgets/{}/receipts", head.budget_id),
                bootstrap,
            )?
            .json(&json!({"ids":ids, "incarnation":head.incarnation,"through":head.version}));
        let result: Value = self
            .response(request)
            .await?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        self.auth.check()?;
        Ok(result)
    }
}

fn append_chunk(buffer: &mut Vec<u8>, length: usize, chunk: &[u8]) -> Result<()> {
    if chunk.len() > length.saturating_sub(buffer.len()) {
        return Err("The sync payload exceeds its advertised length.".into());
    }
    buffer.extend_from_slice(chunk);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chunked_download_cannot_grow_past_the_manifest() {
        let mut body = Vec::new();
        append_chunk(&mut body, 4, b"abc").unwrap();
        assert!(append_chunk(&mut body, 4, b"de").is_err());
        assert_eq!(body, b"abc");
        append_chunk(&mut body, 4, b"d").unwrap();
        assert!(append_chunk(&mut body, 4, b"e").is_err());
        assert_eq!(body, b"abcd");
    }

    #[test]
    fn receipt_is_bound_to_the_frozen_request() {
        let manifest = json!({"kind":"update"});
        let frozen = Mutation {
            sequence: "3",
            digest: "d",
            operation_id: "op",
            manifest: &manifest,
            payload: b"opaque",
        };
        let value = json!({"accountId":"a","sequence":"3","digest":"d","operationId":"op","kind":"update","outcome":"accepted"});
        frozen.verify("a", &value).unwrap();
        for name in value.as_object().unwrap().keys() {
            let mut bad = value.clone();
            bad[name] = "other".into();
            assert!(frozen.verify("a", &bad).is_err(), "{name}");
        }
    }

    #[test]
    fn canonical_manifest_keeps_array_order_and_sorts_nested_keys() {
        assert_eq!(
            canonical(&json!({"z":[2,1],"a":{"z":"b","a":"a"}})),
            r#"{"a":{"a":"a","z":"b"},"z":[2,1]}"#
        );
    }
}
