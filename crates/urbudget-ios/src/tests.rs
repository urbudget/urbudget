use super::*;
use serde_json::json;

fn call(function: unsafe extern "C" fn(*const c_char) -> *mut c_char, request: &str) -> Value {
    let input = CString::new(request).unwrap();
    unsafe {
        let output = function(input.as_ptr());
        let text = CStr::from_ptr(output).to_str().unwrap().to_owned();
        urbudget_free(output);
        serde_json::from_str(&text).unwrap()
    }
}

fn service(method: &str, params: Value) -> Value {
    call(urbudget_service, &json!({"version":1,"method":method,"params":params}).to_string())
}

#[test]
fn malformed_and_missing_requests_return_errors() {
    for request in ["not json", "{\"version\":2,\"method\":\"validate\"}"] {
        let reply = call(urbudget_invoke, request);
        assert_eq!(reply["ok"], false, "{reply}");
        assert!(reply["error"].as_str().is_some_and(|e| !e.is_empty()));
    }
    let reply: Value = unsafe {
        let output = urbudget_invoke(std::ptr::null());
        let text = CStr::from_ptr(output).to_str().unwrap().to_owned();
        urbudget_free(output);
        serde_json::from_str(&text).unwrap()
    };
    assert_eq!(reply["error"], "Missing request");
    unsafe { urbudget_free(std::ptr::null_mut()) };
}

// The runtime is one per process, so its whole life is one test. Its replies come in the
// envelope (`runtime::envelope`): `{ok, budget}`, or `{error: {code, message}, budget}`.
#[test]
fn services_store_budgets_with_revision_checks_and_undo() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("library");
    let early = service("load_budget", json!({}));
    assert_eq!(early, json!({"error":{"code":null,"message":"Initialize the native services first."}}));
    let opened = call(urbudget_initialize, path.to_str().unwrap());
    assert_eq!(opened["ok"], true, "{opened}");
    assert_eq!(call(urbudget_initialize, path.to_str().unwrap())["ok"], true, "reopening the same folder is harmless");
    assert_eq!(call(urbudget_initialize, folder.path().to_str().unwrap())["ok"], false, "the folder cannot change");
    assert_eq!(service("nonsense", json!({}))["error"]["message"], "Unknown native service command: nonsense");

    let initial = service("load_budget", json!({}));
    assert_eq!(initial["ok"]["isNew"], true, "{initial}");
    assert_eq!(initial["budget"], json!({"id":null,"token":null,"changed":false,"replaced":false}));
    let budget = call(urbudget_invoke, &json!({"version":1,"method":"sampleBudget","params":{"month":"2026-10"}}).to_string())["value"].clone();
    let id = service("create_budget", json!({"budget":budget}))["ok"].clone();
    let shown = service("library_open", json!({"id":id}));
    assert_eq!((&shown["budget"]["id"], &shown["budget"]["replaced"]), (&id, &json!(true)), "{shown}");
    let token = shown["ok"]["token"].clone();
    let rename = |name: &str, token: &Value| json!({"steps":[{"patch":{"name":name}}],"expectedToken":token,"month":"2026-10"});
    let second = service("edit_budget", rename("Renamed on iOS", &token));
    assert_eq!(second["ok"]["undoAvailable"], true, "{second}");
    assert_eq!((&second["budget"]["changed"], &second["budget"]["replaced"]), (&json!(true), &json!(false)));
    let stale = service("edit_budget", rename("Stale", &token));
    assert_eq!(stale["error"]["code"], "CONFLICT", "{stale}");
    let undone = service("undo_budget", json!({"expectedToken":second["ok"]["token"],"month":"2026-10"}));
    assert_eq!(undone["ok"]["undoAvailable"], false, "{undone}");
    assert_eq!(service("load_budget", json!({}))["ok"]["budget"]["name"], "Sample budget");

    // Search (Request 57) crosses the same boundary: a session on the open budget, a query bound
    // to it, and the registry the Swift route tests read.
    let token = service("load_budget", json!({}))["ok"]["token"].clone();
    let context = json!({"scene":"scene-1","budget":{"id":id,"token":token},"access":"open","platform":"ios","language":"en",
        "calculation":{"viewMonth":"2026-10","asOfMonth":"2026-10","asOfDate":"2026-10-20"}});
    let contract = urbudget_services::search::contract::CONTRACT_VERSION;
    let opened = service("search_open", json!({"contract":contract,"context":context,"expectedToken":token}));
    let session = opened["ok"]["session"].as_str().unwrap_or_else(|| panic!("{opened}")).to_owned();
    let ready = urbudget_android::services().unwrap().search.wait(&session, std::time::Duration::from_secs(10)).unwrap();
    assert_eq!(ready, urbudget_services::search::contract::SourceState::Complete);
    let page = service("search_query", json!({"context":context,"request":{"session":session,"request":1,"text":"groceries"}}));
    assert_eq!((page["ok"]["session"].as_str(), page["ok"]["request"].as_u64()), (Some(session.as_str()), Some(1)), "{page}");
    assert!(page["ok"]["best"]["key"].as_str().is_some(), "{page}");
    let again = service("search_query", json!({"context":context,"request":{"session":session,"request":1,"text":"groceries"}}));
    assert_eq!(again["error"]["code"], "SEARCH_STALE_REQUEST", "{again}");
    assert_eq!(service("search_registry", json!({}))["ok"]["contract"], contract);
    assert!(service("search_close", json!({"session":session})).get("ok").is_some());
}

#[test]
fn a_service_call_has_room_however_small_the_callers_stack() {
    // What a sync pass needs in an unoptimized build is far past the 512 KB a Swift concurrency
    // thread has; on that stack this would end the process, not fail the test.
    #[inline(never)]
    fn deep(levels: usize) -> usize {
        let frame = [0u8; 16 * 1024];
        std::hint::black_box(&frame);
        if levels == 0 { 0 } else { 1 + deep(levels - 1) }
    }
    let caller = std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(|| super::on_service_stack(|| Ok(deep(128))))
        .unwrap();
    assert_eq!(caller.join().unwrap(), Ok(128));
    // A panic on that thread is an answer, as it is from `urbudget_service`, not a crash.
    let failed: Result<(), String> = super::on_service_stack(|| panic!("inside the service"));
    assert!(failed.is_err());
}
