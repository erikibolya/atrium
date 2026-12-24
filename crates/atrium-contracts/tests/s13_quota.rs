//! The wire model excludes account identity, response blobs and budget fields.
use atrium_contracts::quota::Manual;
use serde_json::json;
#[test]
fn strict_manual_reading() {
    let mut v = json!({"run_id":"00000000-0000-0000-0000-000000000001","edge":"before","reading":{"window":"rolling","used_bp":1200,"step_bp":100,"observed_ms":100,"reset_ms":500}});
    let input: Manual = serde_json::from_value(v.clone()).unwrap();
    assert!(input.reading.valid(100));
    for (key, value) in [
        ("used_bp", 10001),
        ("step_bp", 20),
        ("used_bp", 1201),
        ("observed_ms", 101),
        ("reset_ms", 100),
    ] {
        let mut inv = v.clone();
        inv["reading"][key] = json!(value);
        assert!(
            !serde_json::from_value::<Manual>(inv)
                .unwrap()
                .reading
                .valid(100)
        );
    }
    v["reading"]["raw"] = json!("secret");
    assert!(serde_json::from_value::<Manual>(v).is_err());
}
