-- Cockpit Direct User Bug Reports (v3)
--
-- Write-only user-submitted bug reports from Cockpit's Bug Modal (Ctrl+Shift+E -> "Enviar reporte").
-- Designed to pair with a Supabase Database Webhook (ON INSERT -> Discord / Telegram / WhatsApp / Email / GitHub Issue)
-- so reports arrive in real time while keeping strict zero-read RLS for anon/authenticated clients.

create table if not exists public.bug_reports (
    id uuid primary key default gen_random_uuid(),
    created_at timestamptz not null default now(),
    install_hash text not null default '' check (char_length(install_hash) <= 32),
    app_version text not null default '' check (char_length(app_version) <= 24),
    os text not null default 'oth' check (os in ('win', 'lin', 'mac', 'and', 'ios', 'oth')),
    arch text not null default 'oth' check (arch in ('x64', 'arm64', 'x86', 'arm', 'oth')),
    engine text not null default '' check (char_length(engine) <= 32),
    model text not null default '' check (char_length(model) <= 80),
    category text not null default 'user' check (char_length(category) <= 32),
    reporter_note text not null default '' check (char_length(reporter_note) <= 2000),
    summary text not null default '' check (char_length(summary) <= 240),
    report_text text not null default '' check (char_length(report_text) <= 24000),
    crash_log text not null default '' check (char_length(crash_log) <= 8000),
    status text not null default 'open' check (status in ('open', 'triaged', 'fixed', 'closed'))
);

create index if not exists idx_bug_reports_created_at on public.bug_reports (created_at desc);

alter table public.bug_reports enable row level security;

revoke all on public.bug_reports from anon, authenticated;
grant insert on public.bug_reports to anon, authenticated;

drop policy if exists "bug_reports_insert_only" on public.bug_reports;
create policy "bug_reports_insert_only"
    on public.bug_reports for insert
    to anon, authenticated
    with check (
        status = 'open'
        and char_length(reporter_note) <= 2000
        and char_length(summary) <= 240
        and char_length(report_text) <= 24000
        and char_length(crash_log) <= 8000
        and (char_length(btrim(reporter_note)) > 0 or char_length(btrim(report_text)) > 0 or char_length(btrim(crash_log)) > 0)
    );

-- Owner-only SQL Editor view for quick triage
create or replace view public.v_recent_bug_reports
with (security_invoker = true) as
select
    id,
    created_at,
    status,
    app_version,
    os,
    engine,
    model,
    category,
    reporter_note,
    summary,
    left(report_text, 600) as report_preview,
    (crash_log <> '') as has_crash_log
from public.bug_reports
order by created_at desc
limit 100;

revoke all on public.v_recent_bug_reports from anon, authenticated;
