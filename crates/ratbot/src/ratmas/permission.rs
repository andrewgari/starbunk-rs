use serenity::all::Permissions;

/// `/ratmas start` and `/ratmas assign` require Manage Guild.
pub fn may_run_admin_command(perms: Permissions) -> bool {
    perms.contains(Permissions::MANAGE_GUILD)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manage_guild_is_allowed() {
        assert!(may_run_admin_command(Permissions::MANAGE_GUILD));
    }

    #[test]
    fn administrator_without_manage_guild_flag_is_not_special_cased() {
        assert!(!may_run_admin_command(Permissions::SEND_MESSAGES));
        assert!(!may_run_admin_command(Permissions::empty()));
    }
}
