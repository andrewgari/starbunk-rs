use serenity::all::Permissions;

/// `/ratmas start` and `/ratmas assign` require Manage Guild.
pub fn may_run_admin_command(perms: Permissions) -> bool {
    perms.contains(Permissions::MANAGE_GUILD)
}

/// Interactions (commands and buttons) are honoured only in the configured guild.
pub fn guild_allowed(configured: u64, actual: Option<u64>) -> bool {
    actual == Some(configured)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_guilds_dms_and_missing_guild_are_rejected() {
        assert!(guild_allowed(7, Some(7)));
        assert!(!guild_allowed(7, Some(8)));
        assert!(!guild_allowed(7, None));
    }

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
