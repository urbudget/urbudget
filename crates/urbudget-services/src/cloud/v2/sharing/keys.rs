//! An account's pair of sharing keys, sealed with its sync key, and the envelopes that carry a
//! shared budget's key from its owner to one person.
use super::*;

pub(super) type Secret = Zeroizing<crypto::Key>;
type Public = <Kem as hpke::Kem>::PublicKey;
const INFO: &[u8] = b"urbudget/resource-envelope/1";

/// The public half, as one person knows another's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Contact {
    pub(super) key_id: String,
    pub(super) public_key: String,
}
/// Someone in a budget, by the account and key the owner's device agreed to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Person {
    pub(super) account_id: String,
    #[serde(flatten)]
    pub(super) contact: Contact,
}
impl Person {
    pub(super) fn read(row: &Value) -> Result<Self> {
        let person: Self = serde_json::from_value(row.clone()).map_err(|_| BAD_KEY)?;
        public_key(&person.contact.public_key)?;
        Ok(person)
    }
}

/// What an envelope says. On a hand-over it names the next owner, whom the reader follows from
/// then on, and tells that owner who else is in the budget.
#[derive(Serialize, Deserialize)]
pub(super) struct Letter {
    key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) next: Option<Contact>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) members: BTreeMap<String, Person>,
    /// In the owner's own: which writing of their record the key was made by. A device new to
    /// the budget has nothing else to tell an earlier record by.
    #[serde(default)]
    pub(super) record: u64,
}
impl Letter {
    pub(super) fn new(key: &crypto::Key) -> Self {
        Self { key: BASE64.encode(key), next: None, members: BTreeMap::new(), record: 0 }
    }
    pub(super) fn key(&self) -> Result<Secret> {
        let raw = Zeroizing::new(BASE64.decode(&self.key).map_err(|_| BAD_KEY)?);
        Ok(Zeroizing::new(raw.as_slice().try_into().map_err(|_| BAD_KEY)?))
    }
}

/// Which envelope this is. Both ends name it, and it only opens as itself.
pub(super) struct Seat<'a> {
    pub(super) uid: &'a str,
    pub(super) epoch: u64,
    pub(super) grant: &'a str,
    pub(super) account: &'a str,
}
impl Seat<'_> {
    fn aad(&self, sender: &str, recipient: &str) -> String {
        canonical(&json!([self.uid, self.epoch, sender, self.account, recipient, self.grant]))
    }
}

pub(in super::super) struct Keys {
    id: String,
    private: <Kem as hpke::Kem>::PrivateKey,
    pub(in super::super) proof: Secret,
}

fn public_key(raw: &str) -> Result<Public> {
    Public::from_bytes(&BASE64.decode(raw).map_err(|_| BAD_KEY)?).map_err(|_| BAD_KEY.into())
}
fn bundle_aad(b: &Value, id: &str) -> Vec<u8> {
    canonical(&json!(["urbudget/account-keys/1", b["accountId"], b["keyGeneration"], id])).into_bytes()
}
pub(super) fn provision(key: &crypto::Key, b: &Value) -> Result<Value> {
    let (private, public) = Kem::gen_keypair();
    let id = budgets::new_id();
    let mut raw = Zeroizing::new(private.to_bytes().to_vec());
    raw.extend_from_slice(&*Zeroizing::new(crypto::random::<32>()?));
    let bundle = crypto::seal(key, &bundle_aad(b, &id), &raw)?;
    Ok(json!({"keyId":id,"publicKey":BASE64.encode(public.to_bytes()),"bundle":BASE64.encode(bundle)}))
}

impl Keys {
    pub(in super::super) fn open(key: &crypto::Key, b: &Value) -> Result<Self> {
        let bundle = &b["sharingKey"];
        let id = string(bundle, "keyId")?;
        let encrypted = BASE64.decode(string(bundle, "bundle")?).map_err(|_| BAD_KEY)?;
        let raw = Zeroizing::new(crypto::open(key, &bundle_aad(b, &id), &encrypted).map_err(|_| BAD_KEY)?);
        if raw.len() != 64 {
            return Err(BAD_KEY.into());
        }
        let private = <Kem as hpke::Kem>::PrivateKey::from_bytes(&raw[..32]).map_err(|_| BAD_KEY)?;
        let keys = Self { id, private, proof: Zeroizing::new(raw[32..].try_into().map_err(|_| BAD_KEY)?) };
        if keys.contact().public_key != bundle["publicKey"] {
            return Err(BAD_KEY.into());
        }
        Ok(keys)
    }
    pub(super) fn contact(&self) -> Contact {
        Contact { key_id: self.id.clone(), public_key: BASE64.encode(Kem::sk_to_pk(&self.private).to_bytes()) }
    }
    pub(super) fn seal(&self, seat: &Seat, to: &Contact, letter: &Letter) -> Result<Value> {
        let plain = Zeroizing::new(serde_json::to_vec(letter).map_err(|e| e.to_string())?);
        let sender = OpModeS::Auth((self.private.clone(), Kem::sk_to_pk(&self.private)));
        let (enc, cipher) = hpke::single_shot_seal::<ChaCha20Poly1305, HkdfSha256, Kem>(
            &sender, &public_key(&to.public_key)?, INFO, &plain, seat.aad(&self.id, &to.key_id).as_bytes(),
        ).map_err(|_| BAD_KEY)?;
        let mut sealed = enc.to_bytes().to_vec();
        sealed.extend_from_slice(&cipher);
        Ok(json!({"grant":seat.grant,"keyId":to.key_id,"sealed":BASE64.encode(sealed)}))
    }
    pub(super) fn unseal(&self, seat: &Seat, from: &Contact, sealed: &str) -> Result<Letter> {
        let raw = BASE64.decode(sealed).map_err(|_| BAD_KEY)?;
        if raw.len() <= 32 {
            return Err(BAD_KEY.into());
        }
        let enc = <Kem as hpke::Kem>::EncappedKey::from_bytes(&raw[..32]).map_err(|_| BAD_KEY)?;
        let plain = Zeroizing::new(hpke::single_shot_open::<ChaCha20Poly1305, HkdfSha256, Kem>(
            &OpModeR::Auth(public_key(&from.public_key)?), &self.private, &enc, INFO, &raw[32..],
            seat.aad(&from.key_id, &self.id).as_bytes(),
        ).map_err(|_| BAD_KEY)?);
        serde_json::from_slice(&plain).map_err(|_| BAD_KEY.into())
    }
}
