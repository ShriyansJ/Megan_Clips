//! Your account: making it, signing in and out, passwords and recovery codes.
use super::*;

#[tauri::command(async)]
pub fn account_state(core: Ctx) -> Reply<account::AccountState> {
    Ok(account::state(&core)?)
}

/// Returns the recovery code, to show once.
#[tauri::command(async)]
pub fn create_account(core: Ctx, username: String, email: String, password: String, stay_signed_in: bool) -> Reply<String> {
    Ok(account::create(&core, &username, &email, &password, stay_signed_in)?)
}

#[tauri::command(async)]
pub fn sign_in(core: Ctx, login: String, password: String, stay_signed_in: bool) -> Reply {
    Ok(account::sign_in(&core, &login, &password, stay_signed_in)?)
}

/// Returns the new recovery code: the one you used is spent.
#[tauri::command(async)]
pub fn reset_password(core: Ctx, login: String, code: String, password: String) -> Reply<String> {
    Ok(account::reset_password(&core, &login, &code, &password)?)
}

#[tauri::command(async)]
pub fn change_password(core: Ctx, current: String, password: String) -> Reply {
    Ok(account::change_password(&core, &current, &password)?)
}

#[tauri::command(async)]
pub fn new_recovery_code(core: Ctx, password: String) -> Reply<String> {
    Ok(account::new_recovery_code(&core, &password)?)
}

#[tauri::command(async)]
pub fn set_stay_signed_in(core: Ctx, stay: bool) -> Reply {
    Ok(account::set_stay_signed_in(&core, stay)?)
}

#[tauri::command(async)]
pub fn sign_out(core: Ctx) -> Reply {
    Ok(account::sign_out(&core)?)
}
