// Injected by prepare.py into a private QA copy only. No transport or keychain access.
#[cfg(not(debug_assertions))]
compile_error!("The simulated bank must never ship");
fn fixture_read(state: &SimpleFin) -> Option<String> {
    std::fs::read_to_string(state.usage.with_extension("demo")).ok()
}
fn fixture_response(access: &Access, query: &[(&str,String)]) -> Result<AccountSet,String> {
    let field = |k:&str| query.iter().find(|(key,_)| *key==k).and_then(|(_,v)| v.parse::<i64>().ok());
    let today = Local::now().date_naive();
    let stamp = midnight(today, &Local);
    let range = field("start-date").unwrap_or(0)..field("end-date").unwrap_or(0);
    let mut output=json!({"accounts":[
        {"id":"cash","currency":"USD","balance":"758.00","balance-date":stamp,
         "name":"Daily checking","transactions":[
            {"id":"1","posted":stamp-432000,"amount":"-40","description":"Grocery store","payee":"PayPal"},
            {"id":"2","posted":stamp-345600,"amount":"-110","description":"City dentist","payee":"PayPal"},
            {"id":"3","posted":stamp-259200,"amount":"-100","description":"Card payment"},
            {"id":"4","posted":stamp-172800,"amount":"8","description":"Grocery store refund"},
            {"id":"5","posted":stamp-86400,"amount":"-99","description":"Pending","pending":true}]},
        {"id":"card","currency":"USD","balance":"-120","balance-date":stamp,
         "name":"Rewards card","transactions":[
            {"id":"1","posted":stamp-345600,"amount":"-20","description":"Cinema"},
            {"id":"2","posted":stamp-259200,"amount":"100","description":"Payment received"}]}
    ]});
    for account in output["accounts"].as_array_mut().unwrap() {
        account["transactions"].as_array_mut().unwrap().retain(|t| range.contains(&t["posted"].as_i64().unwrap()));
    }
    if access.user=="partial" && !range.is_empty(){
        output["accounts"][1]["transactions"]=json!([]);
        output["errlist"]=json!([{"account_id":"card","code":"act.missingdata","msg":"Incomplete card history"}]);
    }
    serde_json::from_value(output).map_err(|e|e.to_string())
}
