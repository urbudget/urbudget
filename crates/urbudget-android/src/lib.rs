//! Native transport for both phones: the engine's stateless calls (`invoke_json`, answered by
//! urbudget-services `engine_calls`) and the one service runtime (`initialize`, `service_json`),
//! over JNI here and over C in urbudget-ios. All financial decisions live in `urbudget-core`.
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::{Mutex, OnceLock};
use urbudget_core::t;
use urbudget_services::runtime::Runtime;

const API_VERSION: u32 = 1;
const MAX_REQUEST_BYTES: usize = 64 * 1024 * 1024;

#[derive(Deserialize)]
struct Request {
    version: u32,
    method: String,
    budget: Option<Value>,
    #[serde(default = "empty_object")]
    params: Value,
}

fn empty_object() -> Value {
    json!({})
}

fn dispatch(request: Request) -> Result<Value, String> {
    if request.version != API_VERSION {
        return Err(format!(
            "Unsupported engine API version: {}",
            request.version
        ));
    }
    if !request.params.is_object() {
        return Err("params must be a JSON object".into());
    }
    urbudget_services::engine_calls::call(&request.method, request.budget.as_ref(), &request.params)
}

/// Stable transport boundary. Invalid JSON, validation failures, and panics return
/// structured errors; unwinding never crosses JNI and no request data is logged.
pub fn invoke_json(input: &str) -> String {
    let result = std::panic::catch_unwind(|| {
        if input.len() > MAX_REQUEST_BYTES {
            return Err("Engine request exceeds 64 MiB".into());
        }
        let request = serde_json::from_str(input)
            .map_err(|error| format!("Invalid engine request: {error}"))?;
        dispatch(request)
    })
    .unwrap_or_else(|_| Err(t!("The engine could not complete this request")));
    reply(result)
}

/// A call's answer as both apps read it: `{ok, value}` or `{ok, error}`.
pub fn reply(result: Result<Value, String>) -> String {
    match result {
        Ok(value) => {
            let mut reply = json!({"ok": true});
            reply["value"] = value;
            reply
        }
        Err(error) => json!({"ok":false,"error":error}),
    }
    .to_string()
}

// The app owns one service runtime. Keeping its executor alive preserves OAuth callbacks,
// assistant jobs, sync keys and SQLite revision checks between individual calls.
static SERVICES: OnceLock<Runtime> = OnceLock::new();
static INITIALIZING: Mutex<()> = Mutex::new(());

/// Opens the service runtime (the budget library and secure vault) in `directory`, once for the
/// app's life: again with the same directory is harmless; another one is refused. `prepare` runs
/// just before it first opens (Android's keystore, the iPhone's folder).
pub fn initialize(directory: std::path::PathBuf, prepare: impl FnOnce() -> Result<(), String>) -> Result<Value, String> {
    let _guard = INITIALIZING.lock().map_err(|_| "Initialization failed. Restart the app.")?;
    if let Some(runtime) = SERVICES.get() {
        if runtime.data_dir != directory {
            return Err("The service directory cannot change while the app is running.".into());
        }
    } else {
        prepare()?;
        let runtime = Runtime::new(&directory)?;
        SERVICES.set(runtime).map_err(|_| "The runtime was already initialized.")?;
    }
    Ok(Value::Null)
}

/// A service request (`{version, method, params}`), read and checked, with the runtime that
/// answers it.
pub fn service_request(input: &str) -> Result<(&'static Runtime, String, Value), String> {
    if input.len() > MAX_REQUEST_BYTES {
        return Err("Service request exceeds 64 MiB".into());
    }
    let request: Request = serde_json::from_str(input).map_err(|e| format!("Invalid service request: {e}"))?;
    if request.version != API_VERSION {
        return Err("Unsupported service version".into());
    }
    let runtime = SERVICES.get().ok_or("Initialize the native services first.")?;
    Ok((runtime, request.method, request.params))
}

/// A service call as both phones make it: the runtime's reply in its envelope
/// (`runtime::envelope`: `{ok, budget}` or `{error: {code, message}, budget}`), or, for a request
/// that never reached it, `{error}` alone. `run` is where the call runs (the iPhone's own stack).
pub fn service_json(input: &str, run: impl FnOnce(&'static Runtime, String, Value) -> Value) -> String {
    let reply = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match service_request(input) {
        Ok((runtime, method, params)) => run(runtime, method, params),
        Err(error) => urbudget_services::runtime::failure(&error),
    }))
    .unwrap_or_else(|_| urbudget_services::runtime::failure(&t!("The service could not complete this request.")));
    reply.to_string()
}

/// The runtime, once `initialize` has opened it.
pub fn services() -> Option<&'static Runtime> {
    SERVICES.get()
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_app_urbudget_nativeapp_NativeBridge_invoke(
    mut env: jni::JNIEnv,
    _receiver: jni::objects::JObject,
    request: jni::objects::JString,
) -> jni::sys::jstring {
    let response = match env.get_string(&request) {
        Ok(request) => invoke_json(&String::from(request)),
        Err(_) => json!({"ok":false,"error":"Unable to read engine request"}).to_string(),
    };
    match env.new_string(response) {
        Ok(value) => value.into_raw(),
        Err(_) => {
            // JNI retains its pending allocation exception. Never return a
            // fabricated successful response after an allocation failure.
            std::ptr::null_mut()
        }
    }
}

// The tests compare replies with what these give directly.
#[cfg(test)]
use {serde::Serialize, urbudget_core::{commands::encode, loans, ynab}};
#[cfg(test)]
mod tests;

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_app_urbudget_nativeapp_NativeBridge_initialize(
    mut env: jni::JNIEnv, _receiver: jni::objects::JObject,
    context: jni::objects::JObject, directory: jni::objects::JString,
) -> jni::sys::jstring {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<Value, String> {
        let path = std::path::PathBuf::from(String::from(env.get_string(&directory).map_err(|e| e.to_string())?));
        initialize(path, || urbudget_services::keystore::init(&mut env, &context))
    })).unwrap_or_else(|_| Err("Unable to initialize secure budget storage.".into()));
    env.new_string(reply(result)).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_app_urbudget_nativeapp_NativeBridge_service(
    mut env: jni::JNIEnv, _receiver: jni::objects::JObject, request: jni::objects::JString,
) -> jni::sys::jstring {
    let response = match env.get_string(&request) {
        Ok(request) => service_json(&String::from(request), |runtime, method, params| runtime.answer_now(&method, params)),
        Err(_) => urbudget_services::runtime::failure("Unable to read service request").to_string(),
    };
    env.new_string(response).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}
