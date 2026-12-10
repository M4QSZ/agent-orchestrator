-- Cockpit Security Hardening Migration (v4)
--
-- Idempotent additive hardening:
-- 1) Revoke legacy direct INSERT privileges & drop public insert policies on
--    `public.telemetry_reports` and `public.crash_reports` (superseded by
--    zero-row `public.telemetry_ingest` + private `cockpit_metrics` rollups).
-- 2) Recreate `public.v_model_token_summary` and `public.v_tokens_saved_summary`
--    with `security_invoker = true`, `jsonb_typeof(...) = 'array'` guards, and
--    regex-guarded numeric casts so malformed legacy rows can never DoS owner views.
-- 3) Add 90-day retention pruning for `public.bug_reports` inside
--    `cockpit_metrics.prune_old_data()`.

-- ============================================================================
-- 1. Lock Down Legacy Direct-Insert Telemetry & Crash Tables
-- ============================================================================
drop policy if exists "telemetry_reports_insert_public" on public.telemetry_reports;
drop policy if exists "crash_reports_insert_public" on public.crash_reports;

revoke all on table public.telemetry_reports from public, anon, authenticated;
revoke all on table public.crash_reports from public, anon, authenticated;

do $$
begin
    if exists (
        select 1 from pg_class c
        join pg_namespace n on n.oid = c.relnamespace
        where n.nspname = 'public' and c.relname = 'telemetry_reports_id_seq'
    ) then
        revoke all on sequence public.telemetry_reports_id_seq from public, anon, authenticated;
    end if;

    if exists (
        select 1 from pg_class c
        join pg_namespace n on n.oid = c.relnamespace
        where n.nspname = 'public' and c.relname = 'crash_reports_id_seq'
    ) then
        revoke all on sequence public.crash_reports_id_seq from public, anon, authenticated;
    end if;
end $$;

-- ============================================================================
-- 2. Harden Owner Analytics Views Against Malformed Legacy JSONB Rows
-- ============================================================================
create or replace view public.v_model_token_summary
with (security_invoker = true) as
with combined as (
    select
        engine,
        model_id,
        input_tokens,
        output_tokens,
        cache_tokens,
        turns,
        ttft_ms_sum,
        ttft_samples
    from cockpit_metrics.daily_models
    where day >= current_date - 30
    union all
    select
        coalesce(elem->>'e', elem->>'engine') as engine,
        coalesce(elem->>'m', elem->>'model_id') as model_id,
        case
            when (elem->>'i') ~ '^[0-9]{1,18}$' then (elem->>'i')::bigint
            when (elem->>'input_tokens') ~ '^[0-9]{1,18}$' then (elem->>'input_tokens')::bigint
            else 0
        end as input_tokens,
        case
            when (elem->>'o') ~ '^[0-9]{1,18}$' then (elem->>'o')::bigint
            when (elem->>'output_tokens') ~ '^[0-9]{1,18}$' then (elem->>'output_tokens')::bigint
            else 0
        end as output_tokens,
        case
            when (elem->>'c') ~ '^[0-9]{1,18}$' then (elem->>'c')::bigint
            when (elem->>'cache_tokens') ~ '^[0-9]{1,18}$' then (elem->>'cache_tokens')::bigint
            else 0
        end as cache_tokens,
        case
            when (elem->>'n') ~ '^[0-9]{1,18}$' then (elem->>'n')::bigint
            when (elem->>'turns') ~ '^[0-9]{1,18}$' then (elem->>'turns')::bigint
            else 0
        end as turns,
        case
            when (elem->>'ttft') ~ '^[0-9]{1,18}$' then (elem->>'ttft')::bigint
            when (elem->>'avg_ttft_ms') ~ '^[0-9]{1,18}$' then (elem->>'avg_ttft_ms')::bigint
            else 0
        end as ttft_ms_sum,
        case
            when (
                case
                    when (elem->>'ttft') ~ '^[0-9]{1,18}$' then (elem->>'ttft')::bigint
                    when (elem->>'avg_ttft_ms') ~ '^[0-9]{1,18}$' then (elem->>'avg_ttft_ms')::bigint
                    else 0
                end
            ) > 0 then 1
            else 0
        end as ttft_samples
    from public.telemetry_reports,
         lateral jsonb_array_elements(
             case
                 when jsonb_typeof(model_tokens) = 'array' then model_tokens
                 else '[]'::jsonb
             end
         ) as elem
    where created_at >= now() - interval '30 days'
      and jsonb_typeof(model_tokens) = 'array'
      and jsonb_typeof(elem) = 'object'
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
        case
            when (elem->>'tok') ~ '^[0-9]{1,18}$' then (elem->>'tok')::bigint
            when (elem->>'est_tokens_saved') ~ '^[0-9]{1,18}$' then (elem->>'est_tokens_saved')::bigint
            else 0
        end as est_tokens_saved,
        case
            when (elem->>'n') ~ '^[0-9]{1,18}$' then (elem->>'n')::bigint
            when (elem->>'events') ~ '^[0-9]{1,18}$' then (elem->>'events')::bigint
            else 0
        end as events
    from public.telemetry_reports,
         lateral jsonb_array_elements(
             case
                 when jsonb_typeof(tokens_saved) = 'array' then tokens_saved
                 else '[]'::jsonb
             end
         ) as elem
    where created_at >= now() - interval '30 days'
      and jsonb_typeof(tokens_saved) = 'array'
      and jsonb_typeof(elem) = 'object'
)
select
    source,
    sum(est_tokens_saved) as total_tokens_saved,
    sum(events) as total_events
from combined
group by source
order by total_tokens_saved desc;

revoke all on public.v_model_token_summary, public.v_tokens_saved_summary
    from public, anon, authenticated;

-- ============================================================================
-- 3. Add Bug Reports Retention Pruning (> 90 Days) to Daily Maintenance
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

    -- Prune old user-submitted bug reports (> 90 days)
    delete from public.bug_reports where created_at < now() - interval '90 days';

    -- Scrub expired ephemeral OTPs and prune long-abandoned devices (> 90 days)
    update public.user_devices
    set auto_otp = '', otp_expires_at = null
    where auto_otp <> '' and otp_expires_at is not null and otp_expires_at < now() - interval '10 minutes';

    delete from public.user_devices
    where last_seen_at < now() - interval '90 days';
end;
$$;

revoke all on function cockpit_metrics.prune_old_data(date) from public, anon, authenticated;
