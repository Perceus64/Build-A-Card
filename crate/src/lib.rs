//! WebAssembly core for Build a card.
//!
//! * `encode_share` / `decode_share`: turn the whole card (settings, notes and the
//!   decorated table) into a compact link payload and back. Payloads are
//!   `z` + base64url(raw DEFLATE(JSON)), the same format the page's JavaScript
//!   fallback makes with `CompressionStream("deflate-raw")`, so links made with or
//!   without WebAssembly open everywhere. A `j` prefix means uncompressed JSON.
//! * `encode_compact` / `decode_compact`: the shorter `y` links. The page packs the
//!   card first (defaults left out, short keys, rounded numbers, packed drawings),
//!   then these compress it. The page unpacks and checks every field itself.
//! * Every decoded payload is rebuilt field by field with limits, because a link is
//!   untrusted input: unknown keys are dropped, strings are cut, numbers are clamped
//!   and lists are capped. The page validates again on its side.
//! * `popup_quads`: the folding maths for the paper pop-ups, run every frame.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use miniz_oxide::{deflate::compress_to_vec, inflate::decompress_to_vec_with_limit};
use serde_json::{Map, Value};
use wasm_bindgen::prelude::*;

/// Largest decompressed payload accepted (guards against decompression bombs).
pub const MAX_JSON: usize = 1 << 20;
const MAX_NOTES: usize = 300;
const MAX_ITEMS: usize = 60;
const MAX_LOGO: usize = 60_000;
const MAX_STROKES: usize = 60;
const MAX_STROKE_NUMS: usize = 800;
const MAX_TOTAL_NUMS: usize = 2400;

/// Hand-drawn notes: up to 60 strokes of x,y pairs inside a 300 x 200 box.
fn sanitize_strokes(a: &[Value]) -> Value {
    let mut total = 0;
    let mut out = Vec::new();
    for st in a.iter().take(MAX_STROKES) {
        let Some(nums) = st.as_array() else { continue };
        let mut o = Vec::new();
        for pair in nums.chunks_exact(2) {
            if o.len() >= MAX_STROKE_NUMS || total >= MAX_TOTAL_NUMS {
                break;
            }
            let (Some(x), Some(y)) = (pair[0].as_f64(), pair[1].as_f64()) else { continue };
            if !x.is_finite() || !y.is_finite() {
                continue;
            }
            o.push(Value::from(x.clamp(0.0, 300.0).round() as i64));
            o.push(Value::from(y.clamp(0.0, 200.0).round() as i64));
            total += 2;
        }
        if o.len() >= 2 {
            out.push(Value::Array(o));
        }
    }
    Value::Array(out)
}

// ---------- public, WebAssembly-facing API ----------

#[wasm_bindgen]
pub fn encode_share(json: &str) -> Result<String, JsError> {
    encode(json).map_err(|e| JsError::new(&e))
}

#[wasm_bindgen]
pub fn decode_share(payload: &str) -> Result<String, JsError> {
    decode(payload).map_err(|e| JsError::new(&e))
}

#[wasm_bindgen]
pub fn encode_compact(json: &str) -> Result<String, JsError> {
    compact_encode(json).map_err(|e| JsError::new(&e))
}

#[wasm_bindgen]
pub fn decode_compact(payload: &str) -> Result<String, JsError> {
    compact_decode(payload).map_err(|e| JsError::new(&e))
}

/// Pop-up fold geometry. `params` holds 6 numbers per piece:
/// `Al, Ar, y0, h` for the portrait V-fold (glue distance along the left and right
/// pages, height band) and `a, b, w, xc` for the landscape step fold (height, depth,
/// width, sideways offset): 8 numbers per piece.
/// Returns, per piece, the origin, U edge and V edge of face F then face G
/// (18 numbers per piece) in the card's local space.
#[wasm_bindgen]
pub fn popup_quads(rb: f32, rl: f32, portrait: bool, th: f32, params: &[f32]) -> Vec<f32> {
    quads(rb, rl, portrait, th, params)
}

// ---------- plain Rust (also used by the native tests) ----------

pub fn encode(json: &str) -> Result<String, String> {
    if json.len() > MAX_JSON {
        return Err("card too large".into());
    }
    let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let clean = serde_json::to_string(&sanitize(&v)).map_err(|e| e.to_string())?;
    let z = compress_to_vec(clean.as_bytes(), 9);
    Ok(format!("z{}", URL_SAFE_NO_PAD.encode(z)))
}

pub fn compact_encode(json: &str) -> Result<String, String> {
    if json.len() > MAX_JSON {
        return Err("card too large".into());
    }
    let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if !v.is_object() {
        return Err("card must be an object".into());
    }
    let z = compress_to_vec(json.as_bytes(), 9);
    Ok(format!("y{}", URL_SAFE_NO_PAD.encode(z)))
}

pub fn compact_decode(payload: &str) -> Result<String, String> {
    let body = payload.trim().strip_prefix('y').ok_or("not a compact link")?;
    let bytes = URL_SAFE_NO_PAD
        .decode(body.trim_end_matches('='))
        .map_err(|_| "link is not valid base64url".to_string())?;
    let raw = decompress_to_vec_with_limit(&bytes, MAX_JSON).map_err(|_| "link could not be decompressed".to_string())?;
    let text = String::from_utf8(raw).map_err(|_| "link is not UTF-8".to_string())?;
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if !v.is_object() {
        return Err("card must be an object".into());
    }
    Ok(text)
}

pub fn decode(payload: &str) -> Result<String, String> {
    let payload = payload.trim();
    let (kind, body) = payload.split_at(payload.char_indices().nth(1).map(|(i, _)| i).unwrap_or(payload.len()));
    let bytes = URL_SAFE_NO_PAD
        .decode(body.trim_end_matches('='))
        .map_err(|_| "link is not valid base64url".to_string())?;
    let raw = match kind {
        "z" => decompress_to_vec_with_limit(&bytes, MAX_JSON).map_err(|_| "link could not be decompressed".to_string())?,
        "j" => {
            if bytes.len() > MAX_JSON {
                return Err("card too large".into());
            }
            bytes
        }
        _ => return Err("unknown link format".into()),
    };
    let text = String::from_utf8(raw).map_err(|_| "link is not UTF-8".to_string())?;
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    serde_json::to_string(&sanitize(&v)).map_err(|e| e.to_string())
}

fn cut(v: Option<&Value>, max_chars: usize) -> Option<Value> {
    v.and_then(Value::as_str).map(|s| Value::String(s.chars().take(max_chars).collect()))
}

fn clamp(v: Option<&Value>, lo: f64, hi: f64) -> Option<Value> {
    v.and_then(Value::as_f64).filter(|n| n.is_finite()).map(|n| Value::from(n.max(lo).min(hi)))
}

fn put(m: &mut Map<String, Value>, k: &str, v: Option<Value>) {
    if let Some(v) = v {
        m.insert(k.to_string(), v);
    }
}

fn sanitize_layout(v: &Value) -> Value {
    let mut out = Map::new();
    for shape in ["portrait", "landscape", "square", "slim", "wide"] {
        let Some(sh) = v.get(shape).and_then(Value::as_object) else { continue };
        let mut so = Map::new();
        for (sec, keys) in [("cover", &["title", "to", "logo"][..]), ("inside", &["title", "msg", "from"][..])] {
            let Some(s) = sh.get(sec).and_then(Value::as_object) else { continue };
            let mut seco = Map::new();
            for k in keys {
                let Some(b) = s.get(*k).and_then(Value::as_object) else { continue };
                let mut bo = Map::new();
                put(&mut bo, "x", clamp(b.get("x"), 0.0, 1.0));
                put(&mut bo, "y", clamp(b.get("y"), 0.0, 1.0));
                put(&mut bo, "w", clamp(b.get("w"), 0.15, 1.0));
                put(&mut bo, "s", clamp(b.get("s"), 0.4, 2.5));
                put(&mut bo, "align", cut(b.get("align"), 6));
                put(&mut bo, "font", cut(b.get("font"), 20));
                put(&mut bo, "color", cut(b.get("color"), 7));
                seco.insert(k.to_string(), Value::Object(bo));
            }
            so.insert(sec.to_string(), Value::Object(seco));
        }
        out.insert(shape.to_string(), Value::Object(so));
    }
    Value::Object(out)
}

/// Rebuild a card from untrusted JSON, keeping only known fields within limits.
pub fn sanitize(v: &Value) -> Value {
    let mut out = Map::new();
    out.insert("v".into(), Value::from(1));

    let mut s = Map::new();
    if let Some(src) = v.get("s").and_then(Value::as_object) {
        for (k, n) in [("occasion", 12), ("theme", 16), ("art", 16), ("inner", 12), ("pop", 12), ("shape", 10), ("surface", 10), ("song", 8), ("to", 60), ("title", 40), ("message", 400), ("from", 60), ("envText", 40), ("envSub", 60), ("envLogo", 8), ("envStamp", 8)] {
            put(&mut s, k, cut(src.get(k), n));
        }
        for k in ["popup", "fx", "figs", "build", "envelope", "envPost"] {
            put(&mut s, k, src.get(k).and_then(Value::as_bool).map(Value::Bool));
        }
        put(&mut s, "revealTs", clamp(src.get("revealTs"), 0.0, 9e13));
        if let Some(logo) = src.get("logo").and_then(Value::as_str) {
            let ok = logo.len() <= MAX_LOGO
                && (logo.starts_with("data:image/png;base64,") || logo.starts_with("data:image/jpeg;base64,"))
                && logo.split_once(',').map_or(false, |(_, b)| b.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/' || c == b'='));
            if ok {
                s.insert("logo".into(), Value::String(logo.to_string()));
            }
        }
        if let Some(l) = src.get("layout") {
            s.insert("layout".into(), sanitize_layout(l));
        }
    }
    out.insert("s".into(), Value::Object(s));

    let notes: Vec<Value> = v
        .get("n")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_object)
                .take(MAX_NOTES)
                .map(|n| {
                    let mut m = Map::new();
                    for (k, len) in [("id", 40), ("type", 2), ("by", 40), ("who", 40), ("text", 300), ("font", 30), ("color", 7), ("style", 8), ("sticker", 12)] {
                        put(&mut m, k, cut(n.get(k), len));
                    }
                    put(&mut m, "x", clamp(n.get("x"), 0.0, 1000.0));
                    put(&mut m, "y", clamp(n.get("y"), 0.0, 700.0));
                    put(&mut m, "r", clamp(n.get("r"), -180.0, 180.0));
                    put(&mut m, "s", clamp(n.get("s"), 0.4, 2.2));
                    put(&mut m, "z", clamp(n.get("z"), 0.0, 1e15));
                    put(&mut m, "pw", clamp(n.get("pw"), 2.0, 10.0));
                    if let Some(st) = n.get("strokes").and_then(Value::as_array) {
                        m.insert("strokes".into(), sanitize_strokes(st));
                    }
                    if let Some(av) = n.get("av").and_then(Value::as_object) {
                        let mut a = Map::new();
                        put(&mut a, "h", clamp(av.get("h"), 0.0, 9.0));
                        for (k, len) in [("hc", 7), ("sk", 7), ("o", 7), ("a", 12)] {
                            put(&mut a, k, cut(av.get(k), len));
                        }
                        m.insert("av".into(), Value::Object(a));
                    }
                    Value::Object(m)
                })
                .collect()
        })
        .unwrap_or_default();
    out.insert("n".into(), Value::Array(notes));

    let scene = v.get("sc").and_then(Value::as_array).map(|a| {
        Value::Array(
            a.iter()
                .filter_map(Value::as_object)
                .take(MAX_ITEMS)
                .map(|it| {
                    let mut m = Map::new();
                    put(&mut m, "id", cut(it.get("id"), 40));
                    put(&mut m, "k", cut(it.get("k"), 12));
                    put(&mut m, "c", cut(it.get("c"), 7));
                    put(&mut m, "t", cut(it.get("t"), 24));
                    put(&mut m, "p", cut(it.get("p"), 8));
                    put(&mut m, "v", clamp(it.get("v"), 0.0, 999.0));
                    put(&mut m, "x", clamp(it.get("x"), -20.0, 20.0));
                    put(&mut m, "z", clamp(it.get("z"), -14.0, 10.0));
                    put(&mut m, "r", clamp(it.get("r"), -7.0, 7.0));
                    put(&mut m, "s", clamp(it.get("s"), 0.3, 3.0));
                    Value::Object(m)
                })
                .collect(),
        )
    });
    out.insert("sc".into(), scene.unwrap_or(Value::Null));
    Value::Object(out)
}

pub fn quads(rb: f32, rl: f32, portrait: bool, th: f32, p: &[f32]) -> Vec<f32> {
    let r = [rb.cos(), 0.0, -rb.sin()];
    let l = [rl.cos(), 0.0, -rl.sin()];
    let oz = th * 0.6;
    let mut out = Vec::with_capacity(p.len() / 8 * 18);
    for c in p.chunks_exact(8) {
        let (al, ar, y0, h, a, b, w, xc) = (c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]);
        if portrait {
            // V-fold glued Al along the left page and Ar along the right page.
            // Face F runs parallel to the right page, face G parallel to the left page;
            // they meet on the fold line Al*l + Ar*r. The four corners always form a
            // parallelogram with the spine, so the paper never stretches as the card moves.
            out.extend_from_slice(&[l[0] * al, y0, l[2] * al + oz, r[0] * ar, 0.0, r[2] * ar, 0.0, h, 0.0]);
            out.extend_from_slice(&[l[0] * al + r[0] * ar, y0, l[2] * al + r[2] * ar + oz, -l[0] * al, 0.0, -l[2] * al, 0.0, h, 0.0]);
        } else {
            // Step fold: G stands parallel to the back page, b out from the crease; F is its top.
            let yb = 3.5 + xc - w / 2.0;
            out.extend_from_slice(&[l[0] * a, yb, l[2] * a + oz, 0.0, w, 0.0, r[0] * b, 0.0, r[2] * b]);
            out.extend_from_slice(&[r[0] * b, yb, r[2] * b + oz, 0.0, w, 0.0, l[0] * a, 0.0, l[2] * a]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn round_trip_keeps_the_card() {
        let card = json!({"v":1,"s":{"occasion":"birthday","theme":"navy","inner":"banner","title":"Happy Birthday","popup":true,
            "layout":{"landscape":{"cover":{"title":{"x":0.5,"y":0.27,"font":"abril"}}}}},
            "n":[{"id":"a1","type":"t","who":"Rana","text":"Have a great one! 🎉","x":700.0,"y":350.0,"r":-4.0,"s":1.0,"z":5.0}],
            "sc":[{"id":"d0","k":"cake","x":-6.6,"z":2.2,"r":0.0,"s":1.25,"c":"#ff5d8f"}]});
        let link = encode(&card.to_string()).unwrap();
        assert!(link.starts_with('z'));
        let back: Value = serde_json::from_str(&decode(&link).unwrap()).unwrap();
        assert_eq!(back["n"][0]["text"], "Have a great one! 🎉");
        assert_eq!(back["s"]["layout"]["landscape"]["cover"]["title"]["font"], "abril");
        assert_eq!(back["sc"][0]["k"], "cake");
        let packed = r#"{"v":2,"s":{"occasion":"eid"},"n":[{"w":"Rana","t":"hi"}]}"#;
        let y = compact_encode(packed).unwrap();
        assert!(y.starts_with('y'));
        assert_eq!(compact_decode(&y).unwrap(), packed);
        assert!(compact_decode("y!!!").is_err());
        assert!(compact_encode("[1,2]").is_err());
        let fig = json!({"n":[{"text":"hi","av":{"h":3,"hc":"#222222","sk":"#c68642","o":"#ff5d8f","a":"hat","evil":"x"}}],
            "sc":[{"k":"sign","t":"Bon voyage!","p":"wave","v":42}]});
        let f = sanitize(&fig);
        assert_eq!(f["n"][0]["av"]["a"], "hat");
        assert!(f["n"][0]["av"].get("evil").is_none());
        assert_eq!(f["sc"][0]["t"], "Bon voyage!");
        assert_eq!(f["sc"][0]["v"], 42.0);
        assert_eq!(back["s"]["inner"], "banner");
        let sq = json!({"s":{"shape":"square","layout":{"square":{"cover":{"title":{"y":0.6}}},"bogus":{}}}});
        let c = sanitize(&sq);
        assert_eq!(c["s"]["layout"]["square"]["cover"]["title"]["y"], 0.6);
        assert!(c["s"]["layout"].get("bogus").is_none());
    }

    #[test]
    fn sanitize_clamps_and_drops() {
        let evil = json!({"s":{"title":"x".repeat(500),"script":"<b>","popup":"yes"},
            "n":[{"text":"t","x":1e9,"y":-5,"s":99,"onload":"alert(1)"}],"sc":"nope"});
        let c = sanitize(&evil);
        assert_eq!(c["s"]["title"].as_str().unwrap().chars().count(), 40);
        assert!(c["s"].get("script").is_none() && c["s"].get("popup").is_none());
        assert_eq!(c["n"][0]["x"], 1000.0);
        assert_eq!(c["n"][0]["y"], 0.0);
        assert_eq!(c["n"][0]["s"], 2.2);
        assert!(c["n"][0].get("onload").is_none());
        assert!(c["sc"].is_null());
    }

    #[test]
    fn drawings_logo_and_seal() {
        let big: Vec<Value> = (0..5000).map(|i| Value::from(i as f64)).collect();
        let c = sanitize(&json!({"s":{"revealTs":1.9e12,"logo":"data:image/png;base64,iVBORw0KGgo=","to":"Rana"},
            "n":[{"type":"dr","pw":40,"strokes":[[10.4,20.6,-5,900],big,"junk"]}]}));
        assert_eq!(c["s"]["revealTs"], 1.9e12);
        assert!(c["s"]["logo"].as_str().unwrap().starts_with("data:image/png"));
        assert_eq!(c["n"][0]["pw"], 10.0);
        let st = c["n"][0]["strokes"].as_array().unwrap();
        assert_eq!(st[0], json!([10, 21, 0, 200]));
        assert_eq!(st[1].as_array().unwrap().len(), MAX_STROKE_NUMS);
        let bad = sanitize(&json!({"s":{"logo":"javascript:alert(1)"}}));
        assert!(bad["s"].get("logo").is_none());
        let svg = sanitize(&json!({"s":{"logo":"data:image/svg+xml;base64,PHN2Zz4="}}));
        assert!(svg["s"].get("logo").is_none());
    }

    #[test]
    fn caps_long_lists() {
        let many: Vec<Value> = (0..1000).map(|i| json!({"id":format!("n{i}"),"text":"hi"})).collect();
        let c = sanitize(&json!({"n":many}));
        assert_eq!(c["n"].as_array().unwrap().len(), MAX_NOTES);
    }

    #[test]
    fn rejects_bombs_and_junk() {
        let bomb = format!("z{}", URL_SAFE_NO_PAD.encode(compress_to_vec(&vec![b' '; MAX_JSON + 10], 9)));
        assert!(decode(&bomb).is_err());
        assert!(decode("q123").is_err());
        assert!(decode("z!!!").is_err());
        assert!(decode("").is_err());
    }

    #[test]
    fn plain_json_links_work() {
        let link = format!("j{}", URL_SAFE_NO_PAD.encode(br#"{"s":{"title":"Hi"},"n":[]}"#));
        let back: Value = serde_json::from_str(&decode(&link).unwrap()).unwrap();
        assert_eq!(back["s"]["title"], "Hi");
    }

    #[test]
    fn pop_up_folds_flat_when_open_flat_and_stands_up_when_half_open() {
        let p = [1.5, 1.5, 1.1, 3.9, 2.55, 1.35, 2.02, 0.0];
        // Card laid flat: the fold line sits on the page plane.
        let flat = quads(0.0, -std::f32::consts::PI, true, 0.0, &p);
        assert!(flat[11].abs() < 1e-4, "fold line z = {}", flat[11]);
        // Opened to 100 degrees: the fold comes forward by 2A*cos(50deg).
        let g = (std::f32::consts::PI - 100f32.to_radians()) / 2.0;
        let pop = quads(-g, -std::f32::consts::PI + g, true, 0.0, &p);
        assert!((pop[11] - 2.0 * 1.5 * 50f32.to_radians().cos()).abs() < 1e-3);
        // Landscape stage at 90 degrees: front face stands b out from the crease, a tall.
        let st = quads(0.0, -std::f32::consts::FRAC_PI_2, false, 0.0, &p);
        assert!((st[9] - 1.35).abs() < 1e-4 && (st[17] - 2.55).abs() < 1e-4);
        // Uneven side piece: the fold line sits off-centre, and the paper keeps its size.
        let side = [2.4, 0.9, 0.6, 4.2, 2.2, 1.2, 1.7, -2.3];
        let q = quads(-g, -std::f32::consts::PI + g, true, 0.0, &side);
        let len = |i: usize| (q[i] * q[i] + q[i + 2] * q[i + 2]).sqrt();
        assert!((len(3) - 0.9).abs() < 1e-3 && (len(12) - 2.4).abs() < 1e-3);
        assert!(q[9] < 0.0, "fold line should be left of centre");
        let lq = quads(0.0, -std::f32::consts::FRAC_PI_2, false, 0.0, &side);
        assert!((lq[10] - (3.5 - 2.3 - 0.85)).abs() < 1e-4);
    }
}
