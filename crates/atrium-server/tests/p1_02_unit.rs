//! P1-02 pure unit tests: Argon2id hashing/policy, session/CSRF token primitives, cookie flags,
//! CSRF validation, rate-limiter clock behavior and production auth defaults.

use atrium_contracts::HEADER_CSRF_TOKEN;
use atrium_server::auth::{
    Argon2Config, AuthConfig, Clock, CsrfFailure, DEFAULT_LOGIN_ACCOUNT_MAX_FAILURES,
    DEFAULT_LOGIN_IP_MAX_FAILURES, DEFAULT_LOGIN_WINDOW, DEFAULT_MIN_PASSWORD_CHARS, PasswordError,
    PasswordHasher, PasswordPolicy, PasswordPolicyViolation, RateLimitPolicy,
    SlidingWindowRateLimiter, SystemClock, clear_csrf_cookie_header, clear_session_cookie_header,
    constant_time_eq, cookie_value, csrf_cookie_header, generate_csrf_token,
    generate_session_token, hash_secret, login_account_key, login_ip_key, method_requires_csrf,
    password_change_key, session_cookie_header, validate_csrf, verify_hashed_secret,
};
use atrium_server::config::{
    DATABASE_URL_ENV, DEV_INSECURE_COOKIES_ENV, PUBLIC_URL_ENV, ServerConfig,
};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

fn header_map(entries: &[(&str, &str)]) -> HeaderMap {
    let mut headers = HeaderMap::new();
    for (name, value) in entries {
        headers.append(
            HeaderName::from_bytes(name.as_bytes()).expect("valid header name"),
            HeaderValue::from_str(value).expect("valid header value"),
        );
    }
    headers
}

#[test]
fn argon2id_hashes_are_self_describing_salted_and_verify_with_rehash_detection() {
    let production = PasswordHasher::production();
    assert_eq!(production.config(), Argon2Config::PRODUCTION);
    assert_eq!(production.config().memory_kib, 19 * 1024);
    assert_eq!(production.config().iterations, 2);
    assert_eq!(production.config().parallelism, 1);
    assert_eq!(production.config().output_len, 32);

    let testing = PasswordHasher::testing();
    let password = "TEST correct horse battery staple";
    let hash_one = testing.hash(password).expect("hash password");
    let hash_two = testing.hash(password).expect("hash password again");
    assert!(hash_one.starts_with("$argon2id$v=19$m=1024,t=1,p=1$"));
    assert_ne!(
        hash_one, hash_two,
        "OS-random salts produce distinct hashes"
    );
    assert!(!hash_one.contains(password));

    let verified = testing.verify(password, &hash_one).expect("verify");
    assert!(verified.verified);
    assert!(!verified.needs_rehash);

    let wrong = testing
        .verify("TEST wrong password", &hash_one)
        .expect("wrong password is a normal verification result");
    assert!(!wrong.verified);
    assert!(!wrong.needs_rehash);

    let upgraded = production.verify(password, &hash_one).expect("verify");
    assert!(upgraded.verified);
    assert!(
        upgraded.needs_rehash,
        "cost parameters changed -> rehash due"
    );

    let production_hash = production.hash(password).expect("production hash");
    assert!(production_hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
    let production_verified = production
        .verify(password, &production_hash)
        .expect("verify production hash");
    assert!(production_verified.verified);
    assert!(!production_verified.needs_rehash);

    assert_eq!(
        testing.verify(password, "not-a-phc-hash"),
        Err(PasswordError::InvalidHash)
    );
    let argon2i = production_hash.replacen("$argon2id$", "$argon2i$", 1);
    assert_eq!(
        testing.verify(password, &argon2i),
        Err(PasswordError::UnsupportedAlgorithm)
    );
    assert!(!format!("{hash_one:?}").contains("TEST correct horse"));
    assert!(!PasswordError::HashingFailed.to_string().contains(password));
}

#[test]
fn password_policy_rejects_empty_short_long_weak_and_accepts_strong() {
    let policy = PasswordPolicy::default();
    assert_eq!(policy.min_chars, DEFAULT_MIN_PASSWORD_CHARS);
    assert!(policy.min_chars >= 12);

    assert_eq!(policy.validate(""), Err(PasswordPolicyViolation::Required));
    assert_eq!(
        policy.validate("short"),
        Err(PasswordPolicyViolation::TooShort { min: 12 })
    );
    let overlong = "x".repeat(1025);
    assert_eq!(
        policy.validate(&overlong),
        Err(PasswordPolicyViolation::TooLong { max: 1024 })
    );
    assert_eq!(
        policy.validate("            "),
        Err(PasswordPolicyViolation::TooWeak)
    );
    assert_eq!(
        policy.validate("aaaaaaaaaaaaaaaa"),
        Err(PasswordPolicyViolation::TooWeak)
    );
    assert_eq!(
        policy.validate("PasswordPassword"),
        Err(PasswordPolicyViolation::TooWeak)
    );
    assert!(policy.validate("TEST strong passphrase value").is_ok());

    let custom = PasswordPolicy::new(4, 10);
    assert!(custom.validate("abcd").is_ok());
    assert_eq!(
        custom.validate("abc"),
        Err(PasswordPolicyViolation::TooShort { min: 4 })
    );
    assert_eq!(
        custom.validate("abcdefghijk"),
        Err(PasswordPolicyViolation::TooLong { max: 10 })
    );

    let issue = PasswordPolicyViolation::TooShort { min: 12 }.into_validation_issue();
    assert_eq!(issue.path, "/new_password");
    assert_eq!(issue.code, "too_short");
    let weak_issue = PasswordPolicyViolation::TooWeak.into_validation_issue();
    assert_eq!(weak_issue.path, "/new_password");
    assert_eq!(weak_issue.code, "too_weak");
    assert!(!weak_issue.message.contains("PasswordPassword"));
}

#[test]
fn session_and_csrf_tokens_are_random_base64url_and_hash_to_sha256_hex() {
    let mut sessions = std::collections::BTreeSet::new();
    let mut csrf_tokens = std::collections::BTreeSet::new();
    for _ in 0..16 {
        let session = generate_session_token().expect("session token");
        let csrf = generate_csrf_token().expect("csrf token");
        assert_eq!(session.len(), 43);
        assert_eq!(csrf.len(), 43);
        assert!(
            session
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        );
        assert!(sessions.insert(session));
        assert!(csrf_tokens.insert(csrf));
    }

    assert_eq!(
        hash_secret("abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(hash_secret("abc").len(), 64);
    assert_eq!(hash_secret("").len(), 64);
    assert!(verify_hashed_secret("abc", &hash_secret("abc")));
    assert!(!verify_hashed_secret("abcd", &hash_secret("abc")));
    assert!(constant_time_eq(b"same", b"same"));
    assert!(!constant_time_eq(b"same", b"diff"));
    assert!(!constant_time_eq(b"short", b"longer"));
}

#[test]
fn cookie_headers_have_required_flags_and_toggle_secure_only_by_config() {
    let session = session_cookie_header("TEST_session", true);
    assert!(session.starts_with("atrium_session=TEST_session;"));
    assert!(session.contains("Path=/"));
    assert!(session.contains("HttpOnly"));
    assert!(session.contains("SameSite=Lax"));
    assert!(session.contains("Secure"));
    assert!(!session.contains("Domain="));

    let csrf = csrf_cookie_header("TEST_csrf", true);
    assert!(csrf.starts_with("atrium_csrf=TEST_csrf;"));
    assert!(csrf.contains("Path=/"));
    assert!(csrf.contains("SameSite=Lax"));
    assert!(csrf.contains("Secure"));
    assert!(
        !csrf.contains("HttpOnly"),
        "JS must be able to read CSRF cookie"
    );
    assert!(!csrf.contains("Domain="));

    let insecure_session = session_cookie_header("TEST_session", false);
    assert!(!insecure_session.contains("Secure"));
    assert!(insecure_session.contains("HttpOnly"));
    let insecure_csrf = csrf_cookie_header("TEST_csrf", false);
    assert!(!insecure_csrf.contains("Secure"));

    let cleared_session = clear_session_cookie_header(true);
    assert!(cleared_session.starts_with("atrium_session=;"));
    assert!(cleared_session.contains("Max-Age=0"));
    assert!(cleared_session.contains("HttpOnly"));
    assert!(cleared_session.contains("Secure"));
    let cleared_csrf = clear_csrf_cookie_header(true);
    assert!(cleared_csrf.starts_with("atrium_csrf=;"));
    assert!(cleared_csrf.contains("Max-Age=0"));
    assert!(!cleared_csrf.contains("HttpOnly"));

    let headers = header_map(&[
        (
            "cookie",
            "other=1; atrium_session=TEST_value; atrium_csrf=\"TEST_csrf\"",
        ),
        ("cookie", "atrium_session=TEST_override"),
    ]);
    assert_eq!(
        cookie_value(&headers, "atrium_session").as_deref(),
        Some("TEST_override")
    );
    assert_eq!(
        cookie_value(&headers, "atrium_csrf").as_deref(),
        Some("TEST_csrf")
    );
    assert_eq!(cookie_value(&headers, "missing"), None);
}

#[test]
fn csrf_validation_requires_matching_double_submit_and_bound_session_hash() {
    let session_hash = hash_secret("TEST_csrf_value");
    let cookie = "atrium_session=TEST_session; atrium_csrf=TEST_csrf_value";
    let headers = header_map(&[("cookie", cookie), (HEADER_CSRF_TOKEN, "TEST_csrf_value")]);
    assert_eq!(validate_csrf(&headers, &session_hash, &[]), Ok(()));

    let missing_cookie = header_map(&[(HEADER_CSRF_TOKEN, "TEST_csrf_value")]);
    assert_eq!(
        validate_csrf(&missing_cookie, &session_hash, &[]),
        Err(CsrfFailure::MissingCookie)
    );
    let missing_header = header_map(&[("cookie", cookie)]);
    assert_eq!(
        validate_csrf(&missing_header, &session_hash, &[]),
        Err(CsrfFailure::MissingHeader)
    );
    let mismatch = header_map(&[("cookie", cookie), (HEADER_CSRF_TOKEN, "TEST_other_value")]);
    assert_eq!(
        validate_csrf(&mismatch, &session_hash, &[]),
        Err(CsrfFailure::Mismatch)
    );
    let wrong_session = header_map(&[("cookie", cookie), (HEADER_CSRF_TOKEN, "TEST_csrf_value")]);
    assert_eq!(
        validate_csrf(&wrong_session, &hash_secret("TEST_other_value"), &[]),
        Err(CsrfFailure::SessionMismatch)
    );

    let allowed = vec!["https://app.atrium.test".to_owned()];
    let allowed_origin = header_map(&[
        ("cookie", cookie),
        (HEADER_CSRF_TOKEN, "TEST_csrf_value"),
        ("origin", "https://app.atrium.test"),
    ]);
    assert_eq!(
        validate_csrf(&allowed_origin, &session_hash, &allowed),
        Ok(())
    );
    let evil_origin = header_map(&[
        ("cookie", cookie),
        (HEADER_CSRF_TOKEN, "TEST_csrf_value"),
        ("origin", "https://evil.example.test"),
    ]);
    assert_eq!(
        validate_csrf(&evil_origin, &session_hash, &allowed),
        Err(CsrfFailure::OriginRejected)
    );
    let allowed_referer = header_map(&[
        ("cookie", cookie),
        (HEADER_CSRF_TOKEN, "TEST_csrf_value"),
        ("referer", "https://app.atrium.test/projects/1"),
    ]);
    assert_eq!(
        validate_csrf(&allowed_referer, &session_hash, &allowed),
        Ok(())
    );
    let cross_site = header_map(&[
        ("cookie", cookie),
        (HEADER_CSRF_TOKEN, "TEST_csrf_value"),
        ("sec-fetch-site", "cross-site"),
    ]);
    assert_eq!(
        validate_csrf(&cross_site, &session_hash, &allowed),
        Err(CsrfFailure::CrossSiteRejected)
    );
    let no_origin = header_map(&[("cookie", cookie), (HEADER_CSRF_TOKEN, "TEST_csrf_value")]);
    assert_eq!(validate_csrf(&no_origin, &session_hash, &allowed), Ok(()));
    assert_eq!(CsrfFailure::Mismatch.reason(), "csrf_mismatch");

    assert!(method_requires_csrf(&Method::POST));
    assert!(method_requires_csrf(&Method::PUT));
    assert!(method_requires_csrf(&Method::PATCH));
    assert!(method_requires_csrf(&Method::DELETE));
    assert!(!method_requires_csrf(&Method::GET));
    assert!(!method_requires_csrf(&Method::HEAD));
    assert!(!method_requires_csrf(&Method::OPTIONS));
}

#[test]
fn rate_limiter_locks_out_and_refills_with_injected_clock() {
    let start = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");
    let clock = atrium_server::auth::ManualClock::new(start);
    assert_eq!(Clock::now(&clock), start);
    clock.advance(Duration::seconds(5));
    assert_eq!(clock.current(), start + Duration::seconds(5));
    clock.set(start);

    let limiter = SlidingWindowRateLimiter::new();
    let policy = RateLimitPolicy::login_default();
    assert_eq!(policy.max_failures, 5);
    assert_eq!(policy.window, Duration::minutes(15));
    assert_eq!(
        policy,
        RateLimitPolicy::new(DEFAULT_LOGIN_ACCOUNT_MAX_FAILURES, DEFAULT_LOGIN_WINDOW)
    );

    let key = login_account_key("Owner@Example.Test");
    assert_eq!(key, "login:account:owner@example.test");
    assert_eq!(login_ip_key("203.0.113.9"), "login:ip:203.0.113.9");
    assert!(password_change_key(Uuid::nil()).starts_with("password_change:account:"));

    for _ in 0..5 {
        assert!(limiter.check(&key, policy, start).is_ok());
        limiter.record_failure(&key, policy, start);
    }
    let exceeded = limiter.check(&key, policy, start).expect_err("locked out");
    assert_eq!(exceeded.retry_after_ms(), 15 * 60 * 1000);
    assert_eq!(
        limiter.check("login:account:other@example.test", policy, start),
        Ok(())
    );
    assert_eq!(
        limiter.check(&login_ip_key("203.0.113.9"), policy, start),
        Ok(())
    );

    limiter.clear(&key);
    assert_eq!(limiter.check(&key, policy, start), Ok(()));

    let staggered = "login:account:staggered@example.test";
    for minute in 0..5 {
        limiter.record_failure(staggered, policy, start + Duration::minutes(minute));
    }
    let exceeded = limiter
        .check(staggered, policy, start + Duration::minutes(14))
        .expect_err("still locked");
    assert_eq!(exceeded.retry_after_ms(), 60 * 1000);
    assert_eq!(
        limiter.check(staggered, policy, start + Duration::minutes(15)),
        Ok(()),
        "oldest failure leaves the sliding window"
    );

    let tiny_window = RateLimitPolicy::new(1, Duration::seconds(10));
    limiter.record_failure("short", tiny_window, start);
    assert!(limiter.check("short", tiny_window, start).is_err());
    assert!(
        limiter
            .check("short", tiny_window, start + Duration::seconds(10))
            .is_ok()
    );
    limiter.prune_expired(tiny_window, start + Duration::seconds(30));
}

#[test]
fn auth_config_derives_cookie_security_origins_and_production_defaults() {
    let config = ServerConfig::from_lookup(|name| match name {
        DATABASE_URL_ENV => Some("postgres://atrium:TEST_pw@127.0.0.1:5432/atrium".to_owned()),
        PUBLIC_URL_ENV => Some("https://atrium.example.test".to_owned()),
        _ => None,
    })
    .expect("config");
    let auth_config = AuthConfig::from_server_config(&config);
    assert!(auth_config.cookie_secure);
    assert_eq!(
        auth_config.allowed_origins,
        vec!["https://atrium.example.test".to_owned()]
    );
    assert_eq!(
        auth_config.password_hasher.config(),
        Argon2Config::PRODUCTION
    );
    assert_eq!(auth_config.password_policy, PasswordPolicy::default());
    assert_eq!(
        auth_config.login_account_limit.max_failures,
        DEFAULT_LOGIN_ACCOUNT_MAX_FAILURES
    );
    assert_eq!(
        auth_config.login_ip_limit.max_failures,
        DEFAULT_LOGIN_IP_MAX_FAILURES
    );
    assert_eq!(
        auth_config.login_account_limit.window,
        Duration::minutes(15)
    );

    let insecure = ServerConfig::from_lookup(|name| match name {
        DATABASE_URL_ENV => Some("postgres://atrium:TEST_pw@127.0.0.1:5432/atrium".to_owned()),
        DEV_INSECURE_COOKIES_ENV => Some("1".to_owned()),
        _ => None,
    })
    .expect("config");
    let insecure_auth = AuthConfig::from_server_config(&insecure);
    assert!(!insecure_auth.cookie_secure);
    assert_eq!(insecure_auth.allowed_origins, Vec::<String>::new());

    let custom = AuthConfig::default()
        .with_password_hasher(PasswordHasher::testing())
        .with_session_ttl(Duration::hours(1))
        .with_session_idle_timeout(Duration::minutes(10))
        .with_session_touch_interval(Duration::seconds(30))
        .with_login_limits(
            RateLimitPolicy::new(2, Duration::minutes(1)),
            RateLimitPolicy::new(3, Duration::minutes(1)),
        );
    assert_eq!(custom.password_hasher.config(), Argon2Config::TESTING);
    assert_eq!(custom.session_ttl, Duration::hours(1));
    assert_eq!(custom.session_idle_timeout, Duration::minutes(10));
    assert_eq!(custom.session_touch_interval, Duration::seconds(30));
    assert_eq!(custom.login_account_limit.max_failures, 2);
    assert_eq!(custom.login_ip_limit.max_failures, 3);

    let clock = SystemClock;
    let before = Clock::now(&clock);
    let after = Clock::now(&clock);
    assert!(after >= before);
}
