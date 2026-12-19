-- Production runs migrations and the API as a normal (non-superuser) owner
-- role. Since PostgreSQL 16 the creator of a role is not automatically
-- allowed to SET ROLE to it, so grant that explicitly: the API switches to
-- `retailos_app` for every shop transaction (crates/server/src/db.rs).
DO $$
BEGIN
    EXECUTE format('GRANT retailos_app TO %I WITH SET TRUE, INHERIT FALSE', current_user);
EXCEPTION
    -- Already granted, or running as a superuser that needs no grant.
    WHEN duplicate_object OR invalid_grant_operation THEN NULL;
END
$$;
