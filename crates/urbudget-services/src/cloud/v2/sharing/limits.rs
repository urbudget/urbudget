//! What one person's save may ask of everyone else's device.
//!
//! In a shared budget somebody else writes what this device opens, so its size is checked before
//! anything is built from it. The same measure decides what this device sends, so nobody's own
//! app makes a save the others refuse. The server holds saves to the same chain: a whole copy at
//! least every 32 versions, and pages of 256 KB.
use super::*;

/// How much JSON: its length, and roughly how many values it holds. Real ones take over ten
/// bytes each; `[0,0,0,…]` takes two, and fills the memory from a short text.
#[derive(Clone, Copy, Default)]
struct Size {
    bytes: usize,
    values: usize,
}
/// One page of saves. The 31 between two whole copies come to less than one.
const PAGE: Size = Size { bytes: 2 * 1024 * 1024, values: 250_000 };
/// A whole budget. The 50 MB a sealed one may be is up to 70 MB of text that hardly packs.
const WHOLE: Size = Size { bytes: 96 * 1024 * 1024, values: 8_000_000 };

impl Size {
    fn of(value: &impl Serialize) -> Result<Self> {
        let mut size = Self::default();
        serde_json::to_writer(&mut size, value).map_err(|e| e.to_string())?;
        Ok(size)
    }
    fn within(&self, most: Self) -> bool {
        self.bytes <= most.bytes && self.values <= most.values
    }
}
impl std::io::Write for Size {
    fn write(&mut self, text: &[u8]) -> std::io::Result<usize> {
        self.bytes += text.len();
        self.values += text.iter().filter(|byte| matches!(byte, b',' | b'[' | b'{')).count();
        Ok(text.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn shared(context: &Value) -> bool {
    context["accountId"] == "resource"
}
/// The text of a page, once it is known to be no more than a device can take.
pub(in super::super) fn unpack(context: &Value, packed: &[u8]) -> Result<Vec<u8>> {
    if !shared(context) {
        return crypto::decompress(packed);
    }
    let most = if context["writer"] == "effects-1" { PAGE } else { WHOLE };
    let text = crypto::decompress_within(packed, most.bytes)?;
    let mut size = Size::default();
    std::io::Write::write_all(&mut size, &text).map_err(|e| e.to_string())?;
    if !size.within(most) {
        return Err("This save holds more than a budget can.".into());
    }
    Ok(text)
}
/// Whether `page` can go up as one. Otherwise the whole budget goes instead.
pub(in super::super) fn page_fits(context: &Value, page: &impl Serialize) -> bool {
    !shared(context) || Size::of(page).is_ok_and(|size| size.within(PAGE))
}
pub(in super::super) fn check_whole(context: &Value, copy: &impl Serialize) -> Result<()> {
    if shared(context) && !Size::of(copy)?.within(WHOLE) {
        return Err("PAYLOAD_TOO_LARGE: This budget is larger than a shared one can be.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_that_unpacks_into_more_than_a_device_can_take_is_refused() {
        let packed = |text: &str| crypto::compress(text.as_bytes()).unwrap();
        let page = |account: &str, writer: &str| json!({"accountId":account,"writer":writer});
        let long = packed(&format!("\"{}\"", "a".repeat(PAGE.bytes)));
        assert!(long.len() < 8 * 1024, "small on the way, large once open");
        assert!(unpack(&page("resource", "effects-1"), &long).is_err());
        assert!(unpack(&page("resource", "effects-base-1"), &long).is_ok());
        assert!(unpack(&page("me", "effects-1"), &long).is_ok(), "a private budget has only its own devices' saves");
        for (writer, most) in [("effects-1", PAGE), ("effects-base-1", WHOLE)] {
            let many = packed(&format!("[{}0]", "0,".repeat(most.values)));
            assert!(unpack(&page("resource", writer), &many).is_err());
            assert!(unpack(&page("me", writer), &many).is_ok());
        }
    }

    #[test]
    fn a_device_sends_only_what_the_others_open() {
        let (ours, own) = (json!({"accountId":"resource"}), json!({"accountId":"me"}));
        let long = json!({"saves":"a".repeat(PAGE.bytes)});
        assert!(page_fits(&ours, &json!({"saves":[{"id":"a"}]})) && !page_fits(&ours, &long) && page_fits(&own, &long));
        let many = json!(vec![0; WHOLE.values + 1]);
        assert!(check_whole(&ours, &many).unwrap_err().starts_with("PAYLOAD_TOO_LARGE:"));
        assert!(check_whole(&own, &many).is_ok() && check_whole(&ours, &long).is_ok());
        // The largest budget the server takes, of text that doesn't pack, has room to spare; and
        // 31 pages at their most are one whole copy at its most.
        assert!(WHOLE.bytes > 50 * 1024 * 1024 * 4 / 3 && 31 * PAGE.bytes <= WHOLE.bytes && 31 * PAGE.values <= WHOLE.values);
        let sample = Size::of(&urbudget_core::test_support::sample()).unwrap();
        assert!(sample.bytes / sample.values > 10, "{} bytes, {} values", sample.bytes, sample.values);
    }
}
