// Runs in a private test copy. Each phase is called from a fresh app process.
impl Runtime {
    async fn qa_bank(&self, params: &Value) -> Result<Value, String> {
        macro_rules! verify {
            ($e:expr) => { if !$e { return Err(format!("Bank fixture check failed: {}",stringify!($e))); } }
        }
        macro_rules! call {
            ($name:literal,$p:expr) => {self.dispatch($name,$p).await.map_err(|e|format!("{}: {}",$name,e))?}
        }
        let phase = params["phase"].as_str().unwrap_or_default();
        let from = (chrono::Local::now().date_naive()-chrono::Duration::days(60)).to_string();
        let checkpoint=self.data_dir.join("bank-qa-checkpoint");
        let account = |r:&Value, id:&str| -> Result<Value,String>{
            r["reviews"].as_array().and_then(|reviews|reviews.iter().find(|a|a["accountId"]==id)).cloned().ok_or_else(||format!("Missing review {id}"))
        };
        let choices = |a:&Value| -> Vec<Value> {
            a["rows"].as_array().unwrap().iter().filter(|r|r["duplicate"]!=true).map(|r|{
                let mut row=r.clone();
                row["candidates"]=json!([]);
                json!({"row":row,"action":"new","matchId":null})
            }).collect()
        };
        match phase {
            "connect" => {
                // A repeat of the test gets its own synthetic daily allowance.
                let _ = std::fs::remove_file(self.data_dir.join("simplefin-usage.json"));
                let mut b=domain::Budget::brand_new();
                b.currency="USD".to_string();
                b.name="Offline test bank".to_string();
                let id=call!("create_budget",json!({"budget":b,"localOnly":true}));
                call!("library_open",json!({"id":id}));
                let status=call!("simplefin_connect",json!({"token":"once"}));
                verify!(status["connected"]==true && status["accounts"]==json!([]) && status["messages"]!=json!([]));
            }
            "link" => {
                verify!(call!("simplefin_status",json!({}))["connected"]==true);
                let listed=call!("simplefin_accounts",json!({}));
                verify!(listed["accounts"].as_array().map(Vec::len)==Some(2));
                let mut steps=vec![];
                for (id,kind,expected) in [("cash","checking",100000),("card","creditCard",-20000)] {
                    let p=call!("simplefin_preview",json!({"id":id,"from":from}));
                    verify!(p["openingBalance"]==expected && p["requests"]==2);
                    steps.push(json!({"method":"accountCreate","params":{"id":id,"name":id,"accountType":kind,"balance":expected}}));
                    steps.push(json!({"method":"workflow","params":{"action":{"type":"setBankLink","bankId":id,"accountId":id,"from":from,"requireUnlinked":true}}}));
                }
                call!("edit_budget",json!({"expectedToken":self.load()?["token"],"steps":steps}));
                call!("simplefin_connect",json!({"token":"partial"}));
                let r=call!("simplefin_sync",json!({}));
                let cash=account(&r,"cash")?;
                verify!(cash["error"].is_null() && choices(&cash).len()==4);
                verify!(account(&r,"card")?["error"]=="Incomplete card history");
                verify!(cash["rows"][0]["filing"]["group"].is_null() && cash["rows"][1]["filing"]["group"].is_null());
                verify!(cash["draftKey"].is_string());
                std::fs::write(&checkpoint,cash["draftKey"].as_str().unwrap()).map_err(|e|e.to_string())?;
            }
            "import" => {
                let r=call!("simplefin_sync",json!({}));
                let cash=account(&r,"cash")?;
                verify!(cash["draftKey"]==std::fs::read_to_string(&checkpoint).map_err(|e|e.to_string())?);
                let selected=if params["nativeChoices"].is_array() { params["nativeChoices"].clone() } else { json!(choices(&cash)) };
                verify!(selected.as_array().map(Vec::len) == Some(4));
                let p=json!({"expectedToken":self.load()?["token"],"account":"cash","choices":selected,"through":r["through"]});
                call!("simplefin_import",p.clone());
                verify!(self.dispatch("simplefin_import",p).await.is_err());
                let b=self.load()?;
                verify!(b["budget"]["accounts"][0]["simplefin"]["lastSync"]==r["through"]);
                verify!(b["budget"]["accounts"][1]["simplefin"]["lastSync"].is_null());
            }
            "verify" => {
                call!("simplefin_connect",json!({"token":"complete"}));
                let r=call!("simplefin_sync",json!({}));
                verify!(choices(&account(&r,"cash")?).is_empty());
                let card=account(&r,"card")?;
                verify!(choices(&card).len()==2 && card["from"]==from);
                call!("simplefin_import",json!({"expectedToken":self.load()?["token"],"account":"card","choices":choices(&card),"through":r["through"]}));
                let retry=call!("simplefin_sync",json!({"refresh":false}));
                for id in ["cash","card"] {
                    let a=account(&retry,id)?;
                    verify!(a["error"].is_null() && choices(&a).is_empty());
                }
                let b=self.load()?;
                verify!(b["budget"]["transactions"].as_array().map(Vec::len)==Some(6));
                verify!(call!("simplefin_disconnect",json!({}))["connected"]==false);
                verify!(self.load()?["budget"]==b["budget"]);
            }
            _=>return Err("Unknown fixture phase".into())
        }
        Ok(json!({"phase":phase,"passed":true}))
    }
}
