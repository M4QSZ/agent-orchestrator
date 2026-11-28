-- Cockpit Hybrid Backend Migration:
-- 1) Optional Cockpit Account device directory (`user_devices`) with strict owner-only RLS
-- 2) Opt-in anonymous Crash & CLI diagnostic reports (`crash_reports`, write-only from clients)
-- 3) Opt-in anonymous Usage / Performance / Token aggregates (`telemetry_reports`, write-only from clients)
-- 4) Owner-only SQL analytics views (`security_invoker = true`, revoked from anon/authenticated)
--
-- Zero-Knowledge guarantee: NO chats, NO prompts, NO code, NO diffs, NO file paths, NO API keys.
-- 4G E2EE tunneling stays on Cloudflare Worker (`scripts/relay-worker`).

-- ============================================================================
-- 1. Optional Account Device Directory (PC <-> Phone auto-discovery, 1-tap pair)
-- ============================================================================
create table if not exists public.user_devices (
    id uuid primary key default gen_random_uuid(),
    user_id uuid not null references auth.users(id) on delete cascade,
    node_id text not null check (char_length(node_id) between 4 and 64),
    device_name text not null check (char_length(device_name) between 1 and 80),
    platform text not null check (platform in ('windows', 'linux', 'macos', 'android', 'ios', 'web', 'desktop')),
    lan_origin text not null default '' check (char_length(lan_origin) <= 240),
    relay_origin text not null default '' check (char_length(relay_origin) <= 240),
    auto_otp text not null default '' check (auto_otp = '' or auto_otp ~ '^[0-9]{8}$'),
    otp_expires_at timestamptz,
    last_seen_at timestamptz not null default now(),
    created_at timestamptz not null default now(),
    unique (user_id, node_id)
);

create index if not exists idx_user_devices_user_last_seen
    on public.user_devices (user_id, last_seen_at desc);

alter table public.user_devices enable row level security;

revoke all on public.user_devices from anon, authenticated;
grant select, insert, update, delete on public.user_devices to authenticated;

drop policy if exists "user_devices_select_own" on public.user_devices;
create policy "user_devices_select_own"
    on public.user_devices for select
    to authenticated
    using ((select auth.uid()) = user_id);

drop policy if exists "user_devices_insert_own" on public.user_devices;
create policy "user_devices_insert_own"
    on public.user_devices for insert
    to authenticated
    with check ((select auth.uid()) = user_id);

drop policy if exists "user_devices_update_own" on public.user_devices;
create policy "user_devices_update_own"
    on public.user_devices for update
    to authenticated
    using ((select auth.uid()) = user_id)
    with check ((select auth.uid()) = user_id);

drop policy if exists "user_devices_delete_own" on public.user_devices;
create policy "user_devices_delete_own"
    on public.user_devices for delete
    to authenticated
    using ((select auth.uid()) = user_id);

-- ============================================================================
-- 2. Opt-in Anonymous Crash & CLI Error Reports (NO user_id, NO prompts/paths)
-- ============================================================================
create table if not exists public.crash_reports (
    id bigint generated always as identity primary key,
    schema_version smallint not null default 1 check (schema_version = 1),
    install_hash text not null check (char_length(install_hash) between 8 and 64),
    app_version text not null check (char_length(app_version) <= 32),
    os text not null check (char_length(os) <= 24),
    arch text not null check (char_length(arch) <= 24),
    ram_bucket_gb smallint not null default 0 check (ram_bucket_gb between 0 and 1024),
    engine text not null check (char_length(engine) <= 24),
    category text not null check (char_length(category) <= 24),
    failure_kind text not null check (char_length(failure_kind) <= 48),
    exit_code integer,
    occurrences integer not null default 1 check (occurrences between 1 and 10000),
    created_at timestamptz not null default now()
);

create index if not exists idx_crash_reports_created_at
    on public.crash_reports (created_at desc);

create index if not exists idx_crash_reports_version_engine_kind
    on public.crash_reports (app_version, engine, failure_kind);

alter table public.crash_reports enable row level security;

revoke all on public.crash_reports from anon, authenticated;
grant insert on public.crash_reports to anon, authenticated;
grant usage, select on sequence public.crash_reports_id_seq to anon, authenticated;

drop policy if exists "crash_reports_insert_public" on public.crash_reports;
create policy "crash_reports_insert_public"
    on public.crash_reports for insert
    to anon, authenticated
    with check (
        schema_version = 1
        and char_length(install_hash) between 8 and 64
        and char_length(app_version) <= 32
        and char_length(os) <= 24
        and char_length(engine) <= 24
        and char_length(failure_kind) <= 48
    );

-- ============================================================================
-- 3. Opt-in Anonymous Usage, Performance & Token Aggregates (NO user_id, NO PII)
-- ============================================================================
create table if not exists public.telemetry_reports (
    id bigint generated always as identity primary key,
    schema_version smallint not null default 1 check (schema_version = 1),
    install_hash text not null check (char_length(install_hash) between 8 and 64),
    app_version text not null check (char_length(app_version) <= 32),
    os text not null check (char_length(os) <= 24),
    arch text not null check (char_length(arch) <= 24),
    ram_bucket_gb smallint not null default 0 check (ram_bucket_gb between 0 and 1024),
    ui_jank_slow_frames integer not null default 0 check (ui_jank_slow_frames >= 0),
    features_used text[] not null default '{}',
    tools_health jsonb not null default '[]'::jsonb,
    model_tokens jsonb not null default '[]'::jsonb,
    tokens_saved jsonb not null default '[]'::jsonb,
    created_at timestamptz not null default now()
);

create index if not exists idx_telemetry_reports_created_at
    on public.telemetry_reports (created_at desc);

create index if not exists idx_telemetry_reports_version_os
    on public.telemetry_reports (app_version, os);

alter table public.telemetry_reports enable row level security;

revoke all on public.telemetry_reports from anon, authenticated;
grant insert on public.telemetry_reports to anon, authenticated;
grant usage, select on sequence public.telemetry_reports_id_seq to anon, authenticated;

drop policy if exists "telemetry_reports_insert_public" on public.telemetry_reports;
create policy "telemetry_reports_insert_public"
    on public.telemetry_reports for insert
    to anon, authenticated
    with check (
        schema_version = 1
        and char_length(install_hash) between 8 and 64
        and cardinality(features_used) <= 32
        and pg_column_size(tools_health) <= 4096
        and pg_column_size(model_tokens) <= 4096
        and pg_column_size(tokens_saved) <= 2048
    );

-- ============================================================================
-- 4. Owner-only Analytics Views (Dashboard SQL Editor only; revoked from API)
-- ============================================================================
create or replace view public.v_crash_summary
with (security_invoker = true) as
select
    app_version,
    os,
    engine,
    category,
    failure_kind,
    exit_code,
    sum(occurrences) as total_occurrences,
    count(distinct install_hash) as affected_installs,
    max(created_at) as last_seen_at
from public.crash_reports
where created_at >= now() - interval '30 days'
group by app_version, os, engine, category, failure_kind, exit_code
order by total_occurrences desc;

create or replace view public.v_model_token_summary
with (security_invoker = true) as
select
    coalesce(elem->>'e', elem->>'engine') as engine,
    coalesce(elem->>'m', elem->>'model_id') as model_id,
    sum(coalesce((elem->>'i')::bigint, (elem->>'input_tokens')::bigint, 0)) as total_input_tokens,
    sum(coalesce((elem->>'o')::bigint, (elem->>'output_tokens')::bigint, 0)) as total_output_tokens,
    sum(coalesce((elem->>'c')::bigint, (elem->>'cache_tokens')::bigint, 0)) as total_cache_tokens,
    sum(coalesce((elem->>'n')::bigint, (elem->>'turns')::bigint, 0)) as total_turns,
    round(avg(nullif(coalesce((elem->>'ttft')::numeric, (elem->>'avg_ttft_ms')::numeric), 0)), 1) as avg_ttft_ms
from public.telemetry_reports,
     lateral jsonb_array_elements(model_tokens) as elem
where created_at >= now() - interval '30 days'
group by 1, 2
order by total_turns desc;

create or replace view public.v_tokens_saved_summary
with (security_invoker = true) as
select
    coalesce(elem->>'s', elem->>'source') as source,
    sum(coalesce((elem->>'tok')::bigint, (elem->>'est_tokens_saved')::bigint, 0)) as total_tokens_saved,
    sum(coalesce((elem->>'n')::bigint, (elem->>'events')::bigint, 0)) as total_events
from public.telemetry_reports,
     lateral jsonb_array_elements(tokens_saved) as elem
where created_at >= now() - interval '30 days'
group by 1
order by total_tokens_saved desc;

revoke all on public.v_crash_summary, public.v_model_token_summary, public.v_tokens_saved_summary
    from anon, authenticated;
