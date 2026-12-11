//! Your MEGAN account: a username, email and password asked for when MEGAN opens.
//!
//! It is kept in the library on this PC and never sent anywhere. The password and the recovery code
//! are stored only as Argon2id hashes. Until you sign in, the interface may only use the commands in
//! [`OPEN`]; everything else is refused by the command gate in `lib.rs`. Clipping carries on in the
//! background either way, so a hotkey still saves a clip while MEGAN is locked.
use crate::db::now_ms;
use crate::state::Core;
use anyhow::{anyhow, bail, Result};
use rand_core::{OsRng, RngCore};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::sync::atomic::Ordering;

/// Commands that work before you sign in.
pub const OPEN: &[&str] = &["account_state", "create_account", "sign_in", "reset_password"];

pub const MIN_PASSWORD: usize = 8;
const MAX_PASSWORD: usize = 128;
/// Wrong tries allowed before MEGAN makes you wait, starting at 30 seconds and doubling up to 15 minutes.
const FREE_TRIES: i64 = 5;
const FIRST_WAIT_MS: i64 = 30_000;
const LONGEST_WAIT_MS: i64 = 15 * 60_000;
/// No 0/O or 1/I/L, so a code written on paper reads back the same.
const CODE_LETTERS: &[u8] = b"ABCDEFGHJKMNPQRSTVWXYZ23456789";

#[derive(Clone)]
pub struct Account {
    username: String,
    email: String,
    password: String,
    recovery: String,
    stay_signed_in: bool,
    failures: i64,
    wait_until: i64,
    created_at: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountState {
    exists: bool,
    signed_in: bool,
    username: Option<String>,
    /// Only once you're signed in.
    email: Option<String>,
    stay_signed_in: bool,
    app_name: String,
    logo_image: Option<String>,
}

pub fn read(conn: &Connection) -> Result<Option<Account>> {
    Ok(conn
        .query_row(
            "SELECT username,email,password,recovery,stay_signed_in,failures,wait_until,created_at FROM account WHERE id=1",
            [],
            |r| {
                Ok(Account {
                    username: r.get(0)?,
                    email: r.get(1)?,
                    password: r.get(2)?,
                    recovery: r.get(3)?,
                    stay_signed_in: r.get(4)?,
                    failures: r.get(5)?,
                    wait_until: r.get(6)?,
                    created_at: r.get(7)?,
                })
            },
        )
        .optional()?)
}

/// Puts an account back exactly as it was, or removes it. Used to keep yours through restoring a backup.
pub fn put_back(conn: &Connection, account: Option<&Account>) -> Result<()> {
    conn.execute("DELETE FROM account", [])?;
    if let Some(a) = account {
        conn.execute(
            "INSERT INTO account(id,username,email,password,recovery,stay_signed_in,failures,wait_until,created_at) VALUES(1,?1,?2,?3,?4,?5,?6,?7,?8)",
            params![a.username, a.email, a.password, a.recovery, a.stay_signed_in, a.failures, a.wait_until, a.created_at],
        )?;
    }
    Ok(())
}

/// When MEGAN starts, you're signed in only if you asked to stay signed in.
pub fn start(core: &Core) {
    let stay = read(&core.db.lock()).ok().flatten().is_some_and(|a| a.stay_signed_in);
    core.signed_in.store(stay, Ordering::SeqCst);
}

pub fn signed_in(core: &Core) -> bool {
    core.signed_in.load(Ordering::SeqCst)
}

pub fn state(core: &Core) -> Result<AccountState> {
    let account = read(&core.db.lock())?;
    let settings = core.settings();
    let signed_in = signed_in(core) && account.is_some();
    Ok(AccountState {
        exists: account.is_some(),
        signed_in,
        username: account.as_ref().map(|a| a.username.clone()),
        email: account.as_ref().filter(|_| signed_in).map(|a| a.email.clone()),
        stay_signed_in: account.as_ref().is_some_and(|a| a.stay_signed_in),
        app_name: settings.app_name,
        logo_image: settings.logo_image,
    })
}

/// Makes the account and signs you in. Returns the recovery code, which is shown once.
pub fn create(core: &Core, username: &str, email: &str, password: &str, stay: bool) -> Result<String> {
    let username = check_username(username)?;
    let email = check_email(email)?;
    check_password(password, &username, &email)?;
    let code = recovery_code();
    let (password, recovery) = (hash(password)?, hash(&squash(&code))?);
    let conn = core.db.lock();
    if read(&conn)?.is_some() {
        bail!("There's already an account on this PC. Sign in instead.");
    }
    conn.execute(
        "INSERT INTO account(id,username,email,password,recovery,stay_signed_in,created_at) VALUES(1,?1,?2,?3,?4,?5,?6)",
        params![username, email, password, recovery, stay, now_ms()],
    )?;
    drop(conn);
    tracing::info!("account created");
    core.signed_in.store(true, Ordering::SeqCst);
    Ok(code)
}

/// `login` is your username or your email, in any case.
pub fn sign_in(core: &Core, login: &str, password: &str, stay: bool) -> Result<()> {
    // `&`, not `&&`: the password is checked even for a wrong username, so neither answers faster.
    attempt(core, |a| matches(a, login) & verify(password, &a.password), "That username or password isn't right.")?;
    core.db.lock().execute("UPDATE account SET stay_signed_in=?1 WHERE id=1", [stay])?;
    core.signed_in.store(true, Ordering::SeqCst);
    Ok(())
}

/// For a forgotten password: your recovery code lets you choose a new one. The code is used up and a new one is returned.
pub fn reset_password(core: &Core, login: &str, code: &str, new_password: &str) -> Result<String> {
    let account = attempt(core, |a| matches(a, login) & verify(&squash(code), &a.recovery), "That username or recovery code isn't right.")?;
    check_password(new_password, &account.username, &account.email)?;
    let code = recovery_code();
    core.db.lock().execute("UPDATE account SET password=?1, recovery=?2 WHERE id=1", params![hash(new_password)?, hash(&squash(&code))?])?;
    tracing::info!("password reset with the recovery code");
    core.signed_in.store(true, Ordering::SeqCst);
    Ok(code)
}

pub fn change_password(core: &Core, current: &str, new_password: &str) -> Result<()> {
    let account = attempt(core, |a| verify(current, &a.password), "That isn't your current password.")?;
    check_password(new_password, &account.username, &account.email)?;
    core.db.lock().execute("UPDATE account SET password=?1 WHERE id=1", [hash(new_password)?])?;
    tracing::info!("password changed");
    Ok(())
}

/// A fresh recovery code, for when the old one is lost. The old one stops working.
pub fn new_recovery_code(core: &Core, password: &str) -> Result<String> {
    attempt(core, |a| verify(password, &a.password), "That isn't your password.")?;
    let code = recovery_code();
    core.db.lock().execute("UPDATE account SET recovery=?1 WHERE id=1", [hash(&squash(&code))?])?;
    Ok(code)
}

pub fn set_stay_signed_in(core: &Core, stay: bool) -> Result<()> {
    core.db.lock().execute("UPDATE account SET stay_signed_in=?1 WHERE id=1", [stay])?;
    Ok(())
}

pub fn sign_out(core: &Core) -> Result<()> {
    set_stay_signed_in(core, false)?;
    core.signed_in.store(false, Ordering::SeqCst);
    tracing::info!("signed out");
    Ok(())
}

/// Runs one check against the account, counting wrong tries and making you wait after too many.
fn attempt(core: &Core, check: impl Fn(&Account) -> bool, wrong: &str) -> Result<Account> {
    let account = read(&core.db.lock())?.ok_or_else(|| anyhow!("There's no account on this PC yet."))?;
    let now = now_ms();
    if account.wait_until > now {
        bail!("Too many wrong tries. Try again in {}.", wait_words(account.wait_until - now));
    }
    if check(&account) {
        core.db.lock().execute("UPDATE account SET failures=0, wait_until=0 WHERE id=1", [])?;
        return Ok(account);
    }
    let failures = account.failures + 1;
    let wait = wait_after(failures);
    core.db.lock().execute("UPDATE account SET failures=?1, wait_until=?2 WHERE id=1", params![failures, if wait > 0 { now + wait } else { 0 }])?;
    tracing::warn!("wrong account details ({failures} in a row)");
    if wait > 0 {
        bail!("{wrong} Too many wrong tries, so wait {} before trying again.", wait_words(wait));
    }
    bail!("{wrong}")
}

pub(crate) fn wait_after(failures: i64) -> i64 {
    if failures < FREE_TRIES {
        return 0;
    }
    let doublings = (failures - FREE_TRIES).min(10) as u32;
    (FIRST_WAIT_MS << doublings).min(LONGEST_WAIT_MS)
}

fn wait_words(ms: i64) -> String {
    let s = (ms + 999) / 1000;
    match s {
        0..=59 => format!("{s} second{}", if s == 1 { "" } else { "s" }),
        _ => {
            let m = (s + 59) / 60;
            format!("{m} minute{}", if m == 1 { "" } else { "s" })
        }
    }
}

fn matches(a: &Account, login: &str) -> bool {
    let login = login.trim();
    a.username.eq_ignore_ascii_case(login) || a.email.eq_ignore_ascii_case(login)
}

fn hash(secret: &str) -> Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    Ok(Argon2::default().hash_password(secret.as_bytes(), &salt).map_err(|e| anyhow!("could not protect the password: {e}"))?.to_string())
}

fn verify(secret: &str, stored: &str) -> bool {
    PasswordHash::new(stored).is_ok_and(|h| Argon2::default().verify_password(secret.as_bytes(), &h).is_ok())
}

/// Four groups of four, like `K7QM-2RTX-9VPA-HC4D`.
pub(crate) fn recovery_code() -> String {
    let mut out = String::new();
    while out.len() < 19 {
        let mut b = [0u8; 1];
        OsRng.fill_bytes(&mut b);
        // Bytes past the last whole run of the alphabet would favour its first letters.
        if (b[0] as usize) < 256 - 256 % CODE_LETTERS.len() {
            if out.len() % 5 == 4 {
                out.push('-');
            }
            out.push(CODE_LETTERS[b[0] as usize % CODE_LETTERS.len()] as char);
        }
    }
    out
}

/// A recovery code as typed: any case, with or without dashes or spaces.
pub(crate) fn squash(code: &str) -> String {
    code.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect()
}

pub(crate) fn check_username(name: &str) -> Result<String> {
    let name = name.trim();
    let n = name.chars().count();
    if !(3..=24).contains(&n) || !name.chars().all(|c| c.is_alphanumeric() || "._-".contains(c)) {
        bail!("Choose a username of 3 to 24 letters or numbers. Dots, dashes and underscores are fine too.");
    }
    Ok(name.to_owned())
}

pub(crate) fn check_email(email: &str) -> Result<String> {
    let email = email.trim();
    let ok = email.len() <= 254
        && !email.chars().any(|c| c.is_whitespace() || c.is_control())
        && email.split_once('@').is_some_and(|(user, domain)| {
            !user.is_empty()
                && !domain.contains('@')
                && domain.split('.').count() >= 2
                && domain.split('.').all(|part| !part.is_empty() && !part.starts_with('-') && !part.ends_with('-'))
        });
    if !ok {
        bail!("That doesn't look like an email address.");
    }
    Ok(email.to_owned())
}

pub(crate) fn check_password(password: &str, username: &str, email: &str) -> Result<()> {
    let n = password.chars().count();
    if n < MIN_PASSWORD {
        bail!("Use at least {MIN_PASSWORD} characters for your password.");
    }
    if n > MAX_PASSWORD {
        bail!("Keep your password under {MAX_PASSWORD} characters.");
    }
    if password.trim().eq_ignore_ascii_case(username.trim()) || password.trim().eq_ignore_ascii_case(email.trim()) {
        bail!("Your password can't be your username or email.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords_are_stored_as_hashes_that_still_check() {
        let stored = hash("correct horse").unwrap();
        assert!(stored.starts_with("$argon2id$"));
        assert!(!stored.contains("correct horse"));
        assert!(verify("correct horse", &stored));
        assert!(!verify("Correct horse", &stored));
        assert!(!verify("correct horse", "not a hash"));
        assert_ne!(stored, hash("correct horse").unwrap(), "each hash has its own salt");
    }

    #[test]
    fn recovery_codes_are_readable_and_typed_in_any_form() {
        let code = recovery_code();
        assert_eq!(code.len(), 19);
        assert_eq!(code.matches('-').count(), 3);
        assert!(squash(&code).bytes().all(|b| CODE_LETTERS.contains(&b)));
        assert_eq!(squash(" k7qm 2rtx-9vpa-hc4d "), "K7QM2RTX9VPAHC4D");
        assert_ne!(recovery_code(), recovery_code());
    }

    #[test]
    fn account_details_are_checked() {
        assert_eq!(check_username("  Megan_1 ").unwrap(), "Megan_1");
        for bad in ["me", "has space", "way_too_long_for_a_username", "semi;colon"] {
            assert!(check_username(bad).is_err(), "{bad}");
        }
        assert!(check_email("me@example.com").is_ok());
        assert!(check_email("first.last+clips@mail.co.uk").is_ok());
        for bad in ["me", "me@", "@example.com", "me@example", "me@@example.com", "me @example.com", "me@example..com", "me@-x.com"] {
            assert!(check_email(bad).is_err(), "{bad}");
        }
        assert!(check_password("short", "megan", "m@x.io").is_err());
        assert!(check_password("MeganClips", "meganclips", "m@x.io").is_err());
        assert!(check_password("long enough", "megan", "m@x.io").is_ok());
    }

    #[test]
    fn too_many_wrong_tries_means_waiting_longer_each_time() {
        assert_eq!(wait_after(4), 0);
        assert_eq!(wait_after(5), 30_000);
        assert_eq!(wait_after(6), 60_000);
        assert_eq!(wait_after(7), 120_000);
        assert_eq!(wait_after(40), LONGEST_WAIT_MS);
        assert_eq!(wait_words(30_000), "30 seconds");
        assert_eq!(wait_words(1), "1 second");
        assert_eq!(wait_words(120_000), "2 minutes");
    }
}
