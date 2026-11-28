-- Cockpit Compact Rollup Telemetry & Auto-Retention Migration (v2)
--
-- Storage-first architecture (~300x smaller than append-only raw rows):
-- 1) Private `cockpit_metrics` schema (not exposed to PostgREST Data API, RLS enabled)
-- 2) Pre-aggregated daily rollup tables (`daily_app`, `daily_models`, `daily_tools`,
--    `daily_savings`, `daily_crashes`) updated via atomic UPSERTs instead of storing
--    unbounded per-user raw rows.
-- 3) 8-byte binary `seen_installs` dedup/anti-spam table (max 4 uploads/day/install,
--    auto-purged after 2 days) for exact DAU without long-term hash retention.
-- 4) Zero-row write-only `public.telemetry_ingest` table with strict RLS and a private
--    `BEFORE INSERT` trigger (`cockpit_metrics.trg_ingest_telemetry`, returning NULL so
--    0 raw rows are ever persisted) that atomically upserts compact delta-only v2 payloads
--    (<= 4 KB) with amortized once-per-day auto-pruning of old metrics, legacy raw tables
--    (>14d), expired OTPs, and stale devices (>90d). Zero SECURITY DEFINER functions in `public`.
-- 5) Updated owner-only `security_invoker = true` views + `v_storage_footprint`.

-- ============================================================================
-- 1. Private Metrics Schema & Compact Daily Rollup Tables
-- ============================================================================
create schema if not exists cockpit_metrics;

revoke all on schema cockpit_metrics from public, anon, authenticated;

create table if not exists cockpit_metrics.maintenance_state (
    id smallint primary key default 1 check (id = 1),
    last_pruned_day date not null default date '1970-01-01'
);

insert into cockpit_metrics.maintenance_state (id, last_pruned_day)
values (1, date '1970-01-01')
on conflict (id) do nothing;

create table if not exists cockpit_metrics.seen_installs (
    day date not null,
    install_hash bytea not null check (octet_length(install_hash) = 8),
    reports smallint not null default 1 check (reports between 1 and 8),
    primary key (day, install_hash)
);

create table if not exists cockpit_metrics.daily_app (
    day date not null,
    app_version text not null check (char_length(app_version) <= 24),
    os text not null check (os in ('win', 'lin', 'mac', 'and', 'ios', 'oth')),
    arch text not null check (arch in ('x64', 'arm64', 'x86', 'arm', 'oth')),
    ram_bucket_gb smallint not null default 0 check (ram_bucket_gb between 0 and 1024),
    unique_installs integer not null default 0,
    reports integer not null default 0,
    ui_jank_frames bigint not null default 0,
    f_simple integer not null default 0,
    f_pro integer not null default 0,
    f_auto integer not null default 0,
    f_relay integer not null default 0,
    f_remote integer not null default 0,
    f_multi_pc integer not null default 0,
    f_cloud integer not null default 0,
    f_roblox integer not null default 0,
    f_worktrees integer not null default 0,
    primary key (day, app_version, os, arch, ram_bucket_gb)
);

create table if not exists cockpit_metrics.daily_models (
    day date not null,
    app_version text not null check (char_length(app_version) <= 24),
    engine text not null check (char_length(engine) <= 24),
    model_id text not null check (char_length(model_id) <= 64),
    input_tokens bigint not null default 0,
    output_tokens bigint not null default 0,
    cache_tokens bigint not null default 0,
    turns bigint not null default 0,
    ttft_ms_sum bigint not null default 0,
    ttft_samples bigint not null default 0,
    cache_hit_pct_sum bigint not null default 0,
    cache_hit_samples bigint not null default 0,
    primary key (day, app_version, engine, model_id)
);

create table if not exists cockpit_metrics.daily_tools (
    day date not null,
    app_version text not null check (char_length(app_version) <= 24),
    tool text not null check (char_length(tool) <= 48),
    ok_count bigint not null default 0,
    fail_count bigint not null default 0,
    latency_ms_sum bigint not null default 0,
    samples bigint not null default 0,
    primary key (day, app_version, tool)
);

create table if not exists cockpit_metrics.daily_savings (
    day date not null,
    app_version text not null check (char_length(app_version) <= 24),
    source text not null check (char_length(source) <= 32),
    est_tokens_saved bigint not null default 0,
    events bigint not null default 0,
    primary key (day, app_version, source)
);

create table if not exists cockpit_metrics.daily_crashes (
    day date not null,
    app_version text not null check (char_length(app_version) <= 24),
    os text not null check (os in ('win', 'lin', 'mac', 'and', 'ios', 'oth')),
    engine text not null check (char_length(engine) <= 24),
    category text not null check (char_length(category) <= 24),
    failure_kind text not null check (char_length(failure_kind) <= 48),
    exit_code integer not null default -999999,
    occurrences bigint not null default 0,
    affected_installs integer not null default 0,
    primary key (day, app_version, os, engine, category, failure_kind, exit_code)
);

-- Defense-in-depth RLS on every private metrics table (zero client policies).
alter table cockpit_metrics.maintenance_state enable row level security;
alter table cockpit_metrics.seen_installs enable row level security;
alter table cockpit_metrics.daily_app enable row level security;
alter table cockpit_metrics.daily_models enable row level security;
alter table cockpit_metrics.daily_tools enable row level security;
alter table cockpit_metrics.daily_savings enable row level security;
alter table cockpit_metrics.daily_crashes enable row level security;

revoke all on all tables in schema cockpit_metrics from public, anon, authenticated;

-- ============================================================================
-- 2. Automatic Retention & Storage Pruning (Zero-Cron + Manual/pg_cron Ready)
-- ============================================================================
create or replace function cockpit_metrics.prune_old_data(p_day date default current_date)
returns void
language plpgsql
security definer
set search_path = ''
as $$
begin
    delete from cockpit_metrics.seen_installs where day < p_day - 2;
    delete from cockpit_metrics.daily_app where day < p_day - 365;
    delete from cockpit_metrics.daily_models where day < p_day - 365;
    delete from cockpit_metrics.daily_tools where day < p_day - 180;
    delete from cockpit_metrics.daily_savings where day < p_day - 365;
    delete from cockpit_metrics.daily_crashes where day < p_day - 180;

    -- Prune any legacy raw rows from older Cockpit builds (> 14 days)
    delete from public.telemetry_reports where created_at < now() - interval '14 days';
    delete from public.crash_reports where created_at < now() - interval '14 days';

    -- Scrub expired ephemeral OTPs and prune long-abandoned devices (> 90 days)
    update public.user_devices
    set auto_otp = '', otp_expires_at = null
    where auto_otp <> '' and otp_expires_at is not null and otp_expires_at < now() - interval '10 minutes';

    delete from public.user_devices
    where last_seen_at < now() - interval '90 days';
end;
$$;

revoke all on function cockpit_metrics.prune_old_data(date) from public, anon, authenticated;

-- ============================================================================
-- 3. Zero-Row Write-Only Ingest Table + Private Rollup Trigger (0 Public RPC Warnings)
-- ============================================================================
drop function if exists public.ingest_cockpit_telemetry(jsonb);

create table if not exists public.telemetry_ingest (
    payload jsonb not null check (
        jsonb_typeof(payload) = 'object'
        and pg_column_size(payload) <= 4096
        and coalesce((payload->>'v')::integer, 0) = 2
        and lower(coalesce(payload->>'ih', '')) ~ '^[0-9a-f]{16}$'
    )
);

alter table public.telemetry_ingest enable row level security;

revoke all on public.telemetry_ingest from anon, authenticated;
grant insert on public.telemetry_ingest to anon, authenticated;

drop policy if exists "telemetry_ingest_insert_v2" on public.telemetry_ingest;
create policy "telemetry_ingest_insert_v2"
    on public.telemetry_ingest for insert
    to anon, authenticated
    with check (
        jsonb_typeof(payload) = 'object'
        and pg_column_size(payload) <= 4096
        and coalesce((payload->>'v')::integer, 0) = 2
        and lower(coalesce(payload->>'ih', '')) ~ '^[0-9a-f]{16}$'
    );

create or replace function cockpit_metrics.trg_ingest_telemetry()
returns trigger
language plpgsql
security definer
set search_path = ''
as $$
declare
    p jsonb := new.payload;
    v_day date := (now() at time zone 'utc')::date;
    v_ver integer;
    v_ih_hex text;
    v_ih bytea;
    v_av text;
    v_os text;
    v_ar text;
    v_ram smallint;
    v_fm integer;
    v_jk integer;
    v_reports smallint;
    v_first integer;
    v_pruned smallint;
    v_arr jsonb;
    v_item jsonb;
    v_eng text;
    v_mod text;
    v_in bigint;
    v_out bigint;
    v_cache bigint;
    v_turns bigint;
    v_ttft bigint;
    v_ch bigint;
    v_tool text;
    v_ok bigint;
    v_fail bigint;
    v_ms bigint;
    v_src text;
    v_saved bigint;
    v_ev bigint;
    v_cat text;
    v_fk text;
    v_ec integer;
    v_occ bigint;
begin
    if p is null or pg_catalog.jsonb_typeof(p) <> 'object' or pg_catalog.pg_column_size(p) > 4096 then
        raise exception 'invalid telemetry payload';
    end if;

    v_ver := coalesce((p->>'v')::integer, 0);
    if v_ver <> 2 then
        raise exception 'unsupported schema version';
    end if;

    v_ih_hex := lower(coalesce(p->>'ih', ''));
    if v_ih_hex !~ '^[0-9a-f]{16}$' then
        raise exception 'invalid install hash';
    end if;
    v_ih := pg_catalog.decode(v_ih_hex, 'hex');

    v_av := pg_catalog.btrim(coalesce(p->>'av', ''));
    if pg_catalog.char_length(v_av) < 1 or pg_catalog.char_length(v_av) > 24 then
        raise exception 'invalid app version';
    end if;

    v_os := lower(coalesce(p->>'os', 'oth'));
    if v_os not in ('win', 'lin', 'mac', 'and', 'ios', 'oth') then
        v_os := 'oth';
    end if;

    v_ar := lower(coalesce(p->>'ar', 'oth'));
    if v_ar not in ('x64', 'arm64', 'x86', 'arm', 'oth') then
        v_ar := 'oth';
    end if;

    v_ram := greatest(0, least(1024, coalesce((p->>'ram')::integer, 0)))::smallint;
    v_fm := greatest(0, coalesce((p->>'fm')::integer, 0));
    v_jk := greatest(0, least(1000000, coalesce((p->>'jk')::integer, 0)));

    -- Daily dedup & anti-spam (max 4 uploads/day per anonymous 8-byte install_hash)
    insert into cockpit_metrics.seen_installs (day, install_hash, reports)
    values (v_day, v_ih, 1)
    on conflict (day, install_hash) do update
        set reports = cockpit_metrics.seen_installs.reports + 1
        where cockpit_metrics.seen_installs.reports < 4
    returning reports into v_reports;

    if v_reports is null then
        return null;
    end if;

    v_first := case when v_reports = 1 then 1 else 0 end;

    -- 1) App & feature adoption daily rollup (count unique install & features once/day)
    if v_fm > 0 or v_jk > 0 or (p ? 'mt') or (p ? 'th') or (p ? 'ts') then
        insert into cockpit_metrics.daily_app (
            day, app_version, os, arch, ram_bucket_gb,
            unique_installs, reports, ui_jank_frames,
            f_simple, f_pro, f_auto, f_relay, f_remote,
            f_multi_pc, f_cloud, f_roblox, f_worktrees
        )
        values (
            v_day, v_av, v_os, v_ar, v_ram,
            v_first, 1, v_jk,
            case when v_first = 1 and (v_fm & 1) <> 0 then 1 else 0 end,
            case when v_first = 1 and (v_fm & 2) <> 0 then 1 else 0 end,
            case when v_first = 1 and (v_fm & 4) <> 0 then 1 else 0 end,
            case when v_first = 1 and (v_fm & 8) <> 0 then 1 else 0 end,
            case when v_first = 1 and (v_fm & 16) <> 0 then 1 else 0 end,
            case when v_first = 1 and (v_fm & 32) <> 0 then 1 else 0 end,
            case when v_first = 1 and (v_fm & 64) <> 0 then 1 else 0 end,
            case when v_first = 1 and (v_fm & 128) <> 0 then 1 else 0 end,
            case when v_first = 1 and (v_fm & 256) <> 0 then 1 else 0 end
        )
        on conflict (day, app_version, os, arch, ram_bucket_gb) do update set
            unique_installs = cockpit_metrics.daily_app.unique_installs + excluded.unique_installs,
            reports = cockpit_metrics.daily_app.reports + 1,
            ui_jank_frames = cockpit_metrics.daily_app.ui_jank_frames + excluded.ui_jank_frames,
            f_simple = cockpit_metrics.daily_app.f_simple + excluded.f_simple,
            f_pro = cockpit_metrics.daily_app.f_pro + excluded.f_pro,
            f_auto = cockpit_metrics.daily_app.f_auto + excluded.f_auto,
            f_relay = cockpit_metrics.daily_app.f_relay + excluded.f_relay,
            f_remote = cockpit_metrics.daily_app.f_remote + excluded.f_remote,
            f_multi_pc = cockpit_metrics.daily_app.f_multi_pc + excluded.f_multi_pc,
            f_cloud = cockpit_metrics.daily_app.f_cloud + excluded.f_cloud,
            f_roblox = cockpit_metrics.daily_app.f_roblox + excluded.f_roblox,
            f_worktrees = cockpit_metrics.daily_app.f_worktrees + excluded.f_worktrees;
    end if;

    -- 2) Model token deltas: mt = [[engine, model_id, in, out, cache, turns, avg_ttft_ms, avg_cache_hit_pct], ...]
    v_arr := p->'mt';
    if v_arr is not null and pg_catalog.jsonb_typeof(v_arr) = 'array' then
        if pg_catalog.jsonb_array_length(v_arr) > 10 then
            raise exception 'too many model_tokens entries';
        end if;
        for v_item in select value from pg_catalog.jsonb_array_elements(v_arr) loop
            if pg_catalog.jsonb_typeof(v_item) <> 'array' or pg_catalog.jsonb_array_length(v_item) < 6 then
                continue;
            end if;
            v_eng := left(pg_catalog.btrim(coalesce(v_item->>0, '')), 24);
            v_mod := left(pg_catalog.btrim(coalesce(v_item->>1, '')), 64);
            if v_eng = '' or v_mod = '' then continue; end if;
            v_in := greatest(0, least(500000000::bigint, coalesce((v_item->>2)::bigint, 0)));
            v_out := greatest(0, least(100000000::bigint, coalesce((v_item->>3)::bigint, 0)));
            v_cache := greatest(0, least(500000000::bigint, coalesce((v_item->>4)::bigint, 0)));
            v_turns := greatest(0, least(10000::bigint, coalesce((v_item->>5)::bigint, 0)));
            v_ttft := greatest(0, least(600000::bigint, coalesce((v_item->>6)::bigint, 0)));
            v_ch := greatest(0, least(100::bigint, coalesce((v_item->>7)::bigint, 0)));
            if v_in = 0 and v_out = 0 and v_turns = 0 then continue; end if;

            insert into cockpit_metrics.daily_models (
                day, app_version, engine, model_id,
                input_tokens, output_tokens, cache_tokens, turns,
                ttft_ms_sum, ttft_samples, cache_hit_pct_sum, cache_hit_samples
            )
            values (
                v_day, v_av, v_eng, v_mod,
                v_in, v_out, v_cache, v_turns,
                case when v_ttft > 0 then v_ttft else 0 end,
                case when v_ttft > 0 then 1 else 0 end,
                case when v_ch > 0 then v_ch else 0 end,
                case when v_ch > 0 then 1 else 0 end
            )
            on conflict (day, app_version, engine, model_id) do update set
                input_tokens = cockpit_metrics.daily_models.input_tokens + excluded.input_tokens,
                output_tokens = cockpit_metrics.daily_models.output_tokens + excluded.output_tokens,
                cache_tokens = cockpit_metrics.daily_models.cache_tokens + excluded.cache_tokens,
                turns = cockpit_metrics.daily_models.turns + excluded.turns,
                ttft_ms_sum = cockpit_metrics.daily_models.ttft_ms_sum + excluded.ttft_ms_sum,
                ttft_samples = cockpit_metrics.daily_models.ttft_samples + excluded.ttft_samples,
                cache_hit_pct_sum = cockpit_metrics.daily_models.cache_hit_pct_sum + excluded.cache_hit_pct_sum,
                cache_hit_samples = cockpit_metrics.daily_models.cache_hit_samples + excluded.cache_hit_samples;
        end loop;
    end if;

    -- 3) Tool health deltas: th = [[tool, ok, fail, avg_ms], ...]
    v_arr := p->'th';
    if v_arr is not null and pg_catalog.jsonb_typeof(v_arr) = 'array' then
        if pg_catalog.jsonb_array_length(v_arr) > 10 then
            raise exception 'too many tools_health entries';
        end if;
        for v_item in select value from pg_catalog.jsonb_array_elements(v_arr) loop
            if pg_catalog.jsonb_typeof(v_item) <> 'array' or pg_catalog.jsonb_array_length(v_item) < 3 then
                continue;
            end if;
            v_tool := left(pg_catalog.btrim(coalesce(v_item->>0, '')), 48);
            if v_tool = '' then continue; end if;
            v_ok := greatest(0, least(100000::bigint, coalesce((v_item->>1)::bigint, 0)));
            v_fail := greatest(0, least(100000::bigint, coalesce((v_item->>2)::bigint, 0)));
            v_ms := greatest(0, least(600000::bigint, coalesce((v_item->>3)::bigint, 0)));
            if v_ok = 0 and v_fail = 0 then continue; end if;

            insert into cockpit_metrics.daily_tools (
                day, app_version, tool, ok_count, fail_count, latency_ms_sum, samples
            )
            values (
                v_day, v_av, v_tool, v_ok, v_fail,
                v_ms * (v_ok + v_fail), v_ok + v_fail
            )
            on conflict (day, app_version, tool) do update set
                ok_count = cockpit_metrics.daily_tools.ok_count + excluded.ok_count,
                fail_count = cockpit_metrics.daily_tools.fail_count + excluded.fail_count,
                latency_ms_sum = cockpit_metrics.daily_tools.latency_ms_sum + excluded.latency_ms_sum,
                samples = cockpit_metrics.daily_tools.samples + excluded.samples;
        end loop;
    end if;

    -- 4) Token savings deltas: ts = [[source, est_tokens_saved, events], ...]
    v_arr := p->'ts';
    if v_arr is not null and pg_catalog.jsonb_typeof(v_arr) = 'array' then
        if pg_catalog.jsonb_array_length(v_arr) > 8 then
            raise exception 'too many tokens_saved entries';
        end if;
        for v_item in select value from pg_catalog.jsonb_array_elements(v_arr) loop
            if pg_catalog.jsonb_typeof(v_item) <> 'array' or pg_catalog.jsonb_array_length(v_item) < 3 then
                continue;
            end if;
            v_src := left(pg_catalog.btrim(coalesce(v_item->>0, '')), 32);
            if v_src = '' then continue; end if;
            v_saved := greatest(0, least(500000000::bigint, coalesce((v_item->>1)::bigint, 0)));
            v_ev := greatest(0, least(100000::bigint, coalesce((v_item->>2)::bigint, 0)));
            if v_saved = 0 and v_ev = 0 then continue; end if;

            insert into cockpit_metrics.daily_savings (
                day, app_version, source, est_tokens_saved, events
            )
            values (v_day, v_av, v_src, v_saved, v_ev)
            on conflict (day, app_version, source) do update set
                est_tokens_saved = cockpit_metrics.daily_savings.est_tokens_saved + excluded.est_tokens_saved,
                events = cockpit_metrics.daily_savings.events + excluded.events;
        end loop;
    end if;

    -- 5) Crash deltas: cr = [[engine, category, failure_kind, exit_code_or_null, occurrences], ...]
    v_arr := p->'cr';
    if v_arr is not null and pg_catalog.jsonb_typeof(v_arr) = 'array' then
        if pg_catalog.jsonb_array_length(v_arr) > 10 then
            raise exception 'too many crash entries';
        end if;
        for v_item in select value from pg_catalog.jsonb_array_elements(v_arr) loop
            if pg_catalog.jsonb_typeof(v_item) <> 'array' or pg_catalog.jsonb_array_length(v_item) < 5 then
                continue;
            end if;
            v_eng := left(pg_catalog.btrim(coalesce(v_item->>0, 'unknown')), 24);
            v_cat := left(pg_catalog.btrim(coalesce(v_item->>1, 'agent')), 24);
            v_fk := left(pg_catalog.btrim(coalesce(v_item->>2, 'other')), 48);
            if v_eng = '' then v_eng := 'unknown'; end if;
            if v_cat = '' then v_cat := 'agent'; end if;
            if v_fk = '' then v_fk := 'other'; end if;
            v_ec := case
                when v_item->3 is null or pg_catalog.jsonb_typeof(v_item->3) = 'null' then -999999
                else coalesce((v_item->>3)::integer, -999999)
            end;
            v_occ := greatest(1, least(10000::bigint, coalesce((v_item->>4)::bigint, 1)));

            insert into cockpit_metrics.daily_crashes (
                day, app_version, os, engine, category, failure_kind, exit_code,
                occurrences, affected_installs
            )
            values (v_day, v_av, v_os, v_eng, v_cat, v_fk, v_ec, v_occ, 1)
            on conflict (day, app_version, os, engine, category, failure_kind, exit_code) do update set
                occurrences = cockpit_metrics.daily_crashes.occurrences + excluded.occurrences,
                affected_installs = cockpit_metrics.daily_crashes.affected_installs + 1;
        end loop;
    end if;

    -- Amortized automatic daily cleanup (runs at most once per UTC day)
    update cockpit_metrics.maintenance_state
    set last_pruned_day = v_day
    where id = 1 and last_pruned_day < v_day
    returning id into v_pruned;

    if v_pruned is not null then
        perform cockpit_metrics.prune_old_data(v_day);
    end if;

    -- Returning NULL prevents any raw row from ever being persisted in `public.telemetry_ingest`.
    return null;
end;
$$;

revoke all on function cockpit_metrics.trg_ingest_telemetry() from public, anon, authenticated;

drop trigger if exists trg_telemetry_ingest_rollup on public.telemetry_ingest;
create trigger trg_telemetry_ingest_rollup
    before insert on public.telemetry_ingest
    for each row
    execute function cockpit_metrics.trg_ingest_telemetry();

-- ============================================================================
-- 4. Updated Owner-Only Analytics & Storage Views (SQL Editor only)
-- ============================================================================
create or replace view public.v_crash_summary
with (security_invoker = true) as
with combined as (
    select
        app_version, os, engine, category, failure_kind,
        nullif(exit_code, -999999) as exit_code,
        occurrences as total_occurrences,
        affected_installs::bigint as affected_installs,
        day::timestamptz as last_seen_at
    from cockpit_metrics.daily_crashes
    where day >= current_date - 30
    union all
    select
        app_version,
        case lower(os)
            when 'windows' then 'win'
            when 'linux' then 'lin'
            when 'macos' then 'mac'
            else left(lower(os), 8)
        end as os,
        engine, category, failure_kind, exit_code,
        occurrences::bigint as total_occurrences,
        1::bigint as affected_installs,
        created_at as last_seen_at
    from public.crash_reports
    where created_at >= now() - interval '30 days'
)
select
    app_version, os, engine, category, failure_kind, exit_code,
    sum(total_occurrences)::bigint as total_occurrences,
    sum(affected_installs)::bigint as affected_installs,
    max(last_seen_at) as last_seen_at
from combined
group by app_version, os, engine, category, failure_kind, exit_code
order by total_occurrences desc;

create or replace view public.v_model_token_summary
with (security_invoker = true) as
with combined as (
    select
        engine, model_id,
        input_tokens, output_tokens, cache_tokens, turns,
        ttft_ms_sum, ttft_samples
    from cockpit_metrics.daily_models
    where day >= current_date - 30
    union all
    select
        coalesce(elem->>'e', elem->>'engine') as engine,
        coalesce(elem->>'m', elem->>'model_id') as model_id,
        coalesce((elem->>'i')::bigint, (elem->>'input_tokens')::bigint, 0) as input_tokens,
        coalesce((elem->>'o')::bigint, (elem->>'output_tokens')::bigint, 0) as output_tokens,
        coalesce((elem->>'c')::bigint, (elem->>'cache_tokens')::bigint, 0) as cache_tokens,
        coalesce((elem->>'n')::bigint, (elem->>'turns')::bigint, 0) as turns,
        coalesce((elem->>'ttft')::bigint, (elem->>'avg_ttft_ms')::bigint, 0) as ttft_ms_sum,
        case when coalesce((elem->>'ttft')::bigint, (elem->>'avg_ttft_ms')::bigint, 0) > 0 then 1 else 0 end as ttft_samples
    from public.telemetry_reports,
         lateral jsonb_array_elements(model_tokens) as elem
    where created_at >= now() - interval '30 days'
)
select
    engine,
    model_id,
    sum(input_tokens) as total_input_tokens,
    sum(output_tokens) as total_output_tokens,
    sum(cache_tokens) as total_cache_tokens,
    sum(turns) as total_turns,
    round(
        case when sum(ttft_samples) > 0 then sum(ttft_ms_sum)::numeric / sum(ttft_samples) else null end,
        1
    ) as avg_ttft_ms
from combined
group by engine, model_id
order by total_turns desc;

create or replace view public.v_tokens_saved_summary
with (security_invoker = true) as
with combined as (
    select source, est_tokens_saved, events
    from cockpit_metrics.daily_savings
    where day >= current_date - 30
    union all
    select
        coalesce(elem->>'s', elem->>'source') as source,
        coalesce((elem->>'tok')::bigint, (elem->>'est_tokens_saved')::bigint, 0) as est_tokens_saved,
        coalesce((elem->>'n')::bigint, (elem->>'events')::bigint, 0) as events
    from public.telemetry_reports,
         lateral jsonb_array_elements(tokens_saved) as elem
    where created_at >= now() - interval '30 days'
)
select
    source,
    sum(est_tokens_saved) as total_tokens_saved,
    sum(events) as total_events
from combined
group by source
order by total_tokens_saved desc;

create or replace view public.v_app_adoption_daily
with (security_invoker = true) as
select
    day,
    app_version,
    os,
    sum(unique_installs) as dau,
    sum(reports) as reports,
    sum(ui_jank_frames) as ui_jank_frames,
    sum(f_simple) as modo_simple,
    sum(f_pro) as modo_programador,
    sum(f_auto) as modo_auto,
    sum(f_relay) as relay_4g,
    sum(f_remote) as acceso_remoto,
    sum(f_multi_pc) as multi_equipo,
    sum(f_cloud) as sesion_cockpit,
    sum(f_roblox) as roblox_explorer,
    sum(f_worktrees) as worktrees
from cockpit_metrics.daily_app
where day >= current_date - 30
group by day, app_version, os
order by day desc, dau desc;

create or replace view public.v_tool_health_summary
with (security_invoker = true) as
select
    tool,
    sum(ok_count) as total_ok,
    sum(fail_count) as total_fail,
    round(
        case when sum(ok_count + fail_count) > 0
             then (sum(fail_count)::numeric * 100.0) / sum(ok_count + fail_count)
             else 0 end,
        2
    ) as fail_rate_pct,
    round(
        case when sum(samples) > 0 then sum(latency_ms_sum)::numeric / sum(samples) else 0 end,
        1
    ) as avg_ms
from cockpit_metrics.daily_tools
where day >= current_date - 30
group by tool
order by (sum(ok_count) + sum(fail_count)) desc;

create or replace view public.v_storage_footprint
with (security_invoker = true) as
select
    n.nspname || '.' || c.relname as table_name,
    c.reltuples::bigint as est_rows,
    pg_size_pretty(pg_total_relation_size(c.oid)) as total_size,
    pg_total_relation_size(c.oid) as total_bytes
from pg_class c
join pg_namespace n on n.oid = c.relnamespace
where c.relkind = 'r'
  and n.nspname in ('public', 'cockpit_metrics')
order by pg_total_relation_size(c.oid) desc;

revoke all on
    public.v_crash_summary,
    public.v_model_token_summary,
    public.v_tokens_saved_summary,
    public.v_app_adoption_daily,
    public.v_tool_health_summary,
    public.v_storage_footprint
from anon, authenticated;
