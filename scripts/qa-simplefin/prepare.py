"""Create a private, non-distributable copy with deterministic bank responses.
Run from the repository root with a fresh, dedicated output directory."""
import pathlib, shutil, sys
root = pathlib.Path.cwd().resolve()
qa = pathlib.Path(__file__).resolve().parent
out = pathlib.Path(sys.argv[1]).resolve()
if out == root or (out / 'crates').resolve() == (root / 'crates').resolve():
    raise SystemExit("Choose a separate QA directory")
out.mkdir(parents=True, exist_ok=True)
marker = out / '.synthetic-bank-only'
if not marker.is_file() and any(out.iterdir()):
    raise SystemExit("Create this fixture in an empty directory")
if (out / 'crates').is_symlink():
    raise SystemExit("Refusing to replace linked sources")
marker.touch()
if not (out/'shared').exists():
    (out/'shared').symlink_to(root/'shared',target_is_directory=True)
shutil.copytree(root/'crates',out/'crates',dirs_exist_ok=True,ignore=shutil.ignore_patterns('target'))
src = out/'crates/urbudget-services/src'
p=src/'simplefin.rs'
s=p.read_text()
i=s.index('    vault::store().ok_or_else(')
j=s.index('    if let Ok(mut last)',i)
s=s[:i]+'''    if !matches!(token.as_str(),"once"|"partial"|"complete") { return Err(bad_token()); }
    let access=format!("http://{token}:fixture@127.0.0.1:9765");
    std::fs::write(state.usage.with_extension("demo"), &access).map_err(|e| e.to_string())?;
'''+s[j:]
s=s.replace('store: vault::store(),','store: Some("Offline fixture"),').replace('connected: vault::read(&service())','connected: fixture_read(self)')
s=s.replace('fn access() ->','fn access(state: &SimpleFin) ->').replace('vault::read(&service())','fixture_read(state)').replace('access()?', 'access(state)?')
s=s.replace('vault::delete(&service())?;', 'std::fs::remove_file(state.usage.with_extension("demo")).map_err(|e|e.to_string())?;')
s=s.replace('match list(state, &access).await {','match if token=="once" {Err(offline())} else {list(state, &access).await} {')
i=s.index('{',s.index('async fn fetch('))+1
j=s.index('\n}',i)
s=s[:i]+'\n    fixture_response(access,query)'+s[j:]
i=s.index('{',s.index('pub fn simplefin_open('))+1
s=s[:i]+'\n    Err(bad_token())'+s[s.index('\n}',i):]
assert 'vault::read(' not in s and 'vault::delete(' not in s and 'vault::save(' not in s
p.write_text(s+'\n'+(qa/'fixture.rs').read_text())
p=src/'runtime.rs'
s=p.read_text()
i=s.index('        let _turn',s.index('pub async fn answer('))
s=s[:i]+'''        if method == "qa_bank" {
            let result = Box::pin(self.qa_bank(&p)).await;
            return envelope(method, None, None, result);
        }
'''+s[i:]
p.write_text(s+'\n'+(qa/'driver.rs').read_text())
examples=src.parent/'examples'
examples.mkdir(exist_ok=True)
(examples/'bank_walk.rs').write_text('''fn main(){
    let path=std::env::args().nth(1).unwrap();
    let runtime=urbudget_services::runtime::Runtime::new(std::path::Path::new(&path)).unwrap();
    let phase=std::env::args().nth(2).unwrap();
    println!("{}",runtime.answer_now("qa_bank",serde_json::json!({"phase":phase})));
}
''')
